//! What night steps lead to besides deaths, on real games from a hosted server.

mod common;

use common::Table;
use deaths_door::night_info::NightStepOut;
use deaths_door::routes::game::GameStateBase;
use deaths_door_tablet::ui::turn::{Change, Draft, Turn};
use serde_json::json;

fn step<'a>(game: &'a GameStateBase, name: &str) -> &'a NightStepOut {
    let mut steps = game.night_steps.iter();
    steps.find(|s| s.step.name == name).unwrap()
}

/// The step called `name` once `picks` were tapped and `named` was chosen.
fn turn(game: &GameStateBase, name: &str, picks: &[&str], named: Option<&str>) -> Turn {
    let id = |name: &&str| game.players.iter().find(|p| p.name == *name).unwrap().id;
    let draft = Draft {
        picks: picks.iter().map(id).collect(),
        named: named.map(String::from),
        ..Draft::default()
    };
    Turn::new(game, step(game, name), &draft)
}

fn mark(on: &str, reminder: &str, source: &str) -> Change {
    Change::Mark {
        on: on.into(),
        reminder: reminder.into(),
        source: source.into(),
    }
}

fn becomes(who: &str, character: &str, evil: bool) -> Change {
    Change::Become {
        who: who.into(),
        character: character.into(),
        evil,
    }
}

fn told(turn: &Turn) -> Vec<&str> {
    turn.tells.iter().map(|tell| tell.who.as_str()).collect()
}

fn dead(turn: &Turn) -> Vec<&str> {
    let dead = turn.victims.iter().filter(|(_, dies)| *dies);
    dead.map(|(name, _)| name.as_str()).collect()
}

const MOON: [(&str, &str); 12] = [
    ("Po", "Po"),
    ("Ass", "Assassin"),
    ("Gil", "Gambler"),
    ("Cor", "Courtier"),
    ("Pro", "Professor"),
    ("Goo", "Goon"),
    ("Moo", "Moonchild"),
    ("Tin", "Tinker"),
    ("Gra", "Grandmother"),
    ("Fay", "Fool"),
    ("Exa", "Exorcist"),
    ("Gos", "Gossip"),
];

#[test]
fn abilities_that_work_once_are_used_up() {
    let table = Table::new("once", "bad_moon_rising", &MOON, false);
    let kill = json!({ "name": "Gos", "is_alive": false });
    table.post("/players/set_alive", kill);
    let game = table.game();

    let assassin = turn(&game, "Assassin", &["Gil"], None);
    assert_eq!(assassin.changes, [mark("Ass", "No Ability", "Ass")]);
    assert_eq!(turn(&game, "Assassin", &[], None).changes, []);

    let courtier = turn(&game, "Courtier", &[], Some("Po"));
    let spent = mark("Cor", "No Ability", "Cor");
    assert_eq!(courtier.changes, [mark("Po", "Drunk 1", "Cor"), spent]);
    let nobody = turn(&game, "Courtier", &[], None);
    assert!(nobody.changes.is_empty() && !nobody.waiting);

    let professor = turn(&game, "Professor", &["Gos"], None);
    let spent = mark("Pro", "No Ability", "Pro");
    let revived = Change::Revive("Gos".into());
    assert_eq!(professor.changes, [revived, spent.clone()]);

    // Drunk, it is used up all the same.
    table.mark("Pro", "Drunk", "Goo");
    let game = table.game();
    let professor = turn(&game, "Professor", &["Gos"], None);
    assert_eq!(professor.changes, [spent]);

    // The Fool's, when it saves them.
    let po = turn(&game, "Po", &["Fay"], None);
    assert_eq!(dead(&po), [""; 0]);
    assert_eq!(po.changes, [mark("Fay", "No Ability", "Fay")]);
}

#[test]
fn a_po_who_chose_nobody_chooses_three() {
    let table = Table::new("po", "bad_moon_rising", &MOON, false);
    let game = table.game();
    let nobody = turn(&game, "Po", &[], None);
    assert!(!nobody.waiting);
    assert_eq!(nobody.changes, [mark("Po", "3 Attacks", "Po")]);
    assert_eq!(dead(&turn(&game, "Po", &["Gil"], None)), ["Gil"]);

    table.mark("Po", "3 Attacks", "Po");
    let game = table.game();
    assert!(turn(&game, "Po", &[], None).waiting);
    assert!(turn(&game, "Po", &["Gil"], None).waiting);
    let three = turn(&game, "Po", &["Gil", "Cor", "Pro"], None);
    assert!(!three.waiting);
    assert_eq!(dead(&three), ["Gil", "Cor", "Pro"]);
    assert!(matches!(three.changes.as_slice(), [Change::Unmark { on, .. }] if on == "Po"));
}

#[test]
fn whoever_chooses_the_goon_first_is_drunk() {
    let table = Table::new("goon", "bad_moon_rising", &MOON, false);
    let game = table.game();
    let po = turn(&game, "Po", &["Goo"], None);
    assert_eq!(dead(&po), [""; 0]);
    let turns = Change::Side {
        who: "Goo".into(),
        evil: true,
    };
    assert_eq!(po.changes, [mark("Po", "Drunk", "Goo"), turns]);

    // Only the first of the night, and nothing stops the Assassin.
    table.mark("Exa", "Drunk", "Goo");
    let game = table.game();
    assert_eq!(dead(&turn(&game, "Po", &["Goo"], None)), ["Goo"]);
    assert_eq!(dead(&turn(&game, "Assassin", &["Goo"], None)), ["Goo"]);
}

#[test]
fn some_die_without_being_attacked() {
    let table = Table::new("alone", "bad_moon_rising", &MOON, false);
    let game = table.game();
    let gambler = turn(&game, "Gambler", &["Fay"], None);
    assert!(gambler.waiting && gambler.victims.is_empty());
    assert_eq!(
        dead(&turn(&game, "Gambler", &["Fay"], Some("Fool"))),
        [""; 0]
    );
    assert_eq!(
        dead(&turn(&game, "Gambler", &["Fay"], Some("Goon"))),
        ["Gil"]
    );

    // Choosing the Goon makes them drunk before they are wrong.
    assert_eq!(
        dead(&turn(&game, "Gambler", &["Goo"], Some("Fool"))),
        [""; 0]
    );

    let tinker = turn(&game, "Tinker", &[], None);
    assert_eq!(tinker.victims, [("Tin".to_string(), false)]);

    table.mark("Fay", "Grandchild", "Gra");
    table.mark("Fay", "No Ability", "Fay");
    for name in ["Fay", "Moo"] {
        let kill = json!({ "name": name, "is_alive": false });
        table.post("/players/set_alive", kill);
    }
    let game = table.game();
    assert_eq!(dead(&turn(&game, "Grandmother", &[], None)), ["Gra"]);
    table.mark("Gra", "Poisoned", "Goo");
    let drunk = turn(&table.game(), "Grandmother", &[], None);
    assert_eq!(dead(&drunk), [""; 0]);
    assert!(drunk.warning.unwrap().starts_with("Gra is poisoned"));
}

#[test]
fn a_moonchild_only_takes_the_good() {
    let table = Table::new("moonchild", "bad_moon_rising", &MOON, true);
    table.post("/game/day/begin", json!({}));
    table.post("/game/day/end?player=Moo", json!({}));
    table.post("/game/night/begin", json!({}));
    let game = table.game();
    assert!(!turn(&game, "Moonchild", &[], None).waiting);
    assert_eq!(dead(&turn(&game, "Moonchild", &["Gil"], None)), ["Gil"]);
    assert_eq!(dead(&turn(&game, "Moonchild", &["Ass"], None)), [""; 0]);
}

#[test]
fn an_exorcised_demon_is_told_and_sleeps() {
    let table = Table::new("exorcist", "bad_moon_rising", &MOON, false);
    table.mark("Po", "Chosen", "Exa");
    let game = table.game();
    let exorcist = turn(&game, "Exorcist", &[], None);
    assert_eq!(told(&exorcist), ["Po"]);
    assert!(step(&game, "Po").skip.is_some());
    // Not the same player the night after.
    table.post("/game/day/begin", json!({}));
    table.post("/game/night/begin", json!({}));
    let exorcist = turn(&table.game(), "Exorcist", &[], None);
    assert_eq!(exorcist.barred, ["Po"]);
}

const VIOLETS: [(&str, &str); 12] = [
    ("Fan", "Fang Gu"),
    ("Pit", "Pit-Hag"),
    ("Clo", "Clockmaker"),
    ("Cer", "Cerenovus"),
    ("Phi", "Philosopher"),
    ("Sna", "Snake Charmer"),
    ("Mut", "Mutant"),
    ("Swe", "Sweetheart"),
    ("Bar", "Barber"),
    ("Wit", "Witch"),
    ("Ora", "Oracle"),
    ("Jug", "Juggler"),
];

#[test]
fn an_outsider_becomes_the_fang_gu_once() {
    let table = Table::new("fang", "sects_and_violets", &VIOLETS, false);
    let game = table.game();
    let jump = turn(&game, "Fang Gu", &["Mut"], None);
    assert_eq!(dead(&jump), ["Fan"]);
    let once = mark("Mut", "Once", "Mut");
    assert_eq!(jump.changes, [becomes("Mut", "Fang Gu", true), once]);
    assert_eq!(told(&jump), ["Mut"]);
    assert_eq!(dead(&turn(&game, "Fang Gu", &["Clo"], None)), ["Clo"]);
    table.mark("Clo", "Once", "Clo");
    let game = table.game();
    assert_eq!(dead(&turn(&game, "Fang Gu", &["Mut"], None)), ["Mut"]);
}

#[test]
fn characters_change_at_their_step() {
    let table = Table::new("changes", "sects_and_violets", &VIOLETS, false);
    let game = table.game();

    let hag = turn(&game, "Pit-Hag", &["Clo"], Some("Sage"));
    assert_eq!(hag.changes, [becomes("Clo", "Sage", false)]);
    assert_eq!(told(&hag), ["Clo"]);
    assert_eq!(turn(&game, "Pit-Hag", &["Clo"], Some("Oracle")).changes, []);

    let charmer = turn(&game, "Snake Charmer", &["Fan"], None);
    let poisoned = mark("Fan", "Poisoned", "Fan");
    let (now, was) = (
        becomes("Sna", "Fang Gu", true),
        becomes("Fan", "Snake Charmer", false),
    );
    assert_eq!(charmer.changes, [now, was, poisoned]);
    assert_eq!(told(&charmer), ["Sna", "Fan"]);
    assert!(
        turn(&game, "Snake Charmer", &["Clo"], None)
            .changes
            .is_empty()
    );

    let gains = turn(&game, "Philosopher", &[], Some("Oracle"));
    let [now, is, drunk] = gains.changes.as_slice() else {
        panic!("{:?}", gains.changes);
    };
    assert_eq!(*now, becomes("Phi", "Oracle", false));
    assert_eq!(*is, mark("Phi", "Is the Philosopher", "Phi"));
    assert_eq!(*drunk, mark("Ora", "Drunk", "Phi"));

    table.mark("Clo", "Mad", "Cer");
    let game = table.game();
    assert!(turn(&game, "Cerenovus", &[], None).waiting);
    let mad = turn(&game, "Cerenovus", &[], Some("Sage"));
    assert_eq!(told(&mad), ["Clo"]);

    // A Juggler nobody marked anything for hasn't necessarily guessed none.
    table.mark("Sna", "Poisoned", "Fan");
    let harmless = turn(&table.game(), "Snake Charmer", &["Fan"], None);
    assert_eq!(harmless.changes, []);
}

#[test]
fn the_barber_lets_the_demon_swap_two() {
    let table = Table::new("barber", "sects_and_violets", &VIOLETS, true);
    table.post("/game/day/begin", json!({}));
    table.post("/game/day/end?player=Bar", json!({}));
    table.post("/game/night/begin", json!({}));
    let game = table.game();
    let swap = turn(&game, "Barber", &["Clo", "Wit"], None);
    let (one, other) = (
        becomes("Clo", "Witch", false),
        becomes("Wit", "Clockmaker", true),
    );
    assert_eq!(swap.changes, [one, other]);
    assert!(!turn(&game, "Barber", &[], None).waiting);

    // Nobody marked what the Juggler guessed, so it has to be asked.
    let juggler = turn(&game, "Juggler", &[], None);
    assert!(juggler.waiting && juggler.choices.iter().all(|c| !c.on));
}

#[test]
fn some_demons_poison_whoever_is_beside_them() {
    let town = [
        ("Clo", "Clockmaker"),
        ("Mut", "Mutant"),
        ("Noa", "No Dashii"),
        ("Ora", "Oracle"),
        ("Wit", "Witch"),
        ("Sag", "Sage"),
    ];
    let table = Table::new("dashii", "sects_and_violets", &town, true);
    let dusk = turn(&table.game(), "Dusk", &[], None);
    let both = [
        mark("Clo", "Poisoned", "Noa"),
        mark("Ora", "Poisoned", "Noa"),
    ];
    assert_eq!(dusk.changes, both);
    table.mark("Clo", "Poisoned", "Noa");
    table.mark("Ora", "Poisoned", "Noa");
    assert!(turn(&table.game(), "Dusk", &[], None).changes.is_empty());

    let town = [
        ("Clo", "Clockmaker"),
        ("Mut", "Mutant"),
        ("Vig", "Vigormortis"),
        ("Wit", "Witch"),
        ("Sag", "Sage"),
    ];
    let table = Table::new("vigor", "sects_and_violets", &town, false);
    let kept = turn(&table.game(), "Vigormortis", &["Wit"], None);
    assert_eq!(kept.changes, [mark("Wit", "Has Ability", "Vig")]);
    assert!(kept.waiting, "one neighbour has to be poisoned");
    assert_eq!(kept.marks[0].can, ["Clo", "Sag"]);
    let killed = turn(&table.game(), "Vigormortis", &["Sag"], None);
    assert!(killed.changes.is_empty() && !killed.waiting);
}
