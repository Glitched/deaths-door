//! Setting up a game: the counts, the bag, the seats, and dealing on a server.

mod common;

use std::collections::HashSet;

use common::Table as Hosted;
use deaths_door::character_type::CharacterType;
use deaths_door::script_name::ScriptName;
use deaths_door_tablet::ui::plan::{Bag, Plan, Regulars, Step, Table, cast, needs_bluffs, split};
use serde_json::{Value, json};
use uuid::Uuid;

const TB: ScriptName = ScriptName::TroubleBrewing;

fn names(names: &str) -> Vec<String> {
    names.split(' ').map(str::to_string).collect()
}

fn bag(characters: &[&str]) -> Bag {
    let characters = characters.iter().map(|c| c.to_string()).collect();
    Bag {
        characters,
        ..Bag::default()
    }
}

/// Send a plan's request to a real server.
fn send(table: &Hosted, request: deaths_door_tablet::link::Request) {
    let path = request.path.to_string();
    table.post(&path, request.body);
}

#[test]
fn counts_are_those_on_the_setup_sheet() {
    let sheet = [
        [3, 0, 1, 1],
        [3, 1, 1, 1],
        [5, 0, 1, 1],
        [5, 1, 1, 1],
        [5, 2, 1, 1],
        [7, 0, 2, 1],
        [7, 1, 2, 1],
        [7, 2, 2, 1],
        [9, 0, 3, 1],
        [9, 1, 3, 1],
        [9, 2, 3, 1],
    ];
    for (players, counts) in (5..=15).zip(sheet) {
        assert_eq!(split(players), counts, "{players} players");
        assert_eq!(counts.iter().sum::<usize>(), players);
    }
}

#[test]
fn characters_change_the_counts() {
    let need = |script, players, characters: &[&str]| bag(characters).need(cast(script), players);
    assert_eq!(need(TB, 12, &["Baron"]), [5, 4, 2, 1]);
    // There are only 4 Outsiders.
    assert_eq!(need(TB, 15, &["Baron"]), [7, 4, 3, 1]);
    let sv = ScriptName::SectsAndViolets;
    assert_eq!(need(sv, 12, &["Fang Gu"]), [6, 3, 2, 1]);
    assert_eq!(need(sv, 12, &["Vigormortis"]), [8, 1, 2, 1]);
    assert_eq!(need(sv, 10, &["Vigormortis"]), [7, 0, 2, 1]);
    // The Godfather goes either way, whichever the bag is nearer to.
    let bmr = ScriptName::BadMoonRising;
    assert_eq!(
        need(bmr, 8, &["Godfather", "Goon", "Moonchild"]),
        [4, 2, 1, 1]
    );
    assert_eq!(need(bmr, 8, &["Godfather"])[1], 0);
    assert_eq!(need(bmr, 7, &["Godfather"]), [4, 1, 1, 1], "none to remove");
}

#[test]
fn filling_always_makes_a_bag_that_can_be_dealt() {
    for script in ScriptName::ALL {
        let cast = cast(script);
        for players in 5..=15 {
            for _ in 0..40 {
                let mut bag = Bag::default();
                bag.fill(cast, players);
                assert_eq!(bag.missing(cast, players), None, "{players}: {bag:?}");
                let all: HashSet<&String> = bag
                    .characters
                    .iter()
                    .chain(bag.believes.values())
                    .chain(&bag.bluffs)
                    .collect();
                let bluffs = if needs_bluffs(players) { 3 } else { 0 };
                assert_eq!(all.len(), players + bag.believes.len() + bluffs, "{bag:?}");
            }
        }
    }
}

#[test]
fn a_godfather_adds_or_removes_an_outsider() {
    let cast = cast(ScriptName::BadMoonRising);
    let mut counts = HashSet::new();
    for _ in 0..60 {
        let mut bag = bag(&["Godfather"]);
        bag.fill(cast, 8);
        assert_eq!(bag.missing(cast, 8), None);
        counts.insert(bag.have(cast)[1]);
    }
    assert_eq!(counts, HashSet::from([0, 2]));
}

#[test]
fn nobody_can_claim_to_be_the_drunk_or_the_lunatic() {
    for script in ScriptName::ALL {
        let cast = cast(script);
        let bag = Bag::default();
        let free: Vec<&str> = bag.free(cast).iter().map(|c| c.name.as_str()).collect();
        assert!(!free.is_empty());
        assert!(!free.contains(&"Drunk") && !free.contains(&"Lunatic"));
    }
}

#[test]
fn filling_keeps_what_was_chosen() {
    let cast = cast(TB);
    for _ in 0..60 {
        // Six Townsfolk leave no room for a Baron, who needs one of them back.
        let chosen = [
            "Chef", "Monk", "Empath", "Virgin", "Mayor", "Slayer", "Drunk",
        ];
        let mut bag = bag(&chosen);
        bag.bluff("Soldier");
        bag.fill(cast, 12);
        assert!(
            chosen
                .iter()
                .all(|c| bag.characters.contains(&c.to_string()))
        );
        assert!(!bag.characters.contains(&"Baron".to_string()));
        assert_eq!(bag.bluffs[0], "Soldier");
        assert_eq!(bag.missing(cast, 12), None);
    }
}

#[test]
fn a_bag_says_what_it_needs() {
    let cast = cast(TB);
    let mut bag = bag(&["Imp", "Baron", "Chef", "Monk", "Empath", "Virgin", "Drunk"]);
    let missing = |bag: &Bag| bag.missing(cast, 8);
    let off: Vec<String> = bag.off(cast, 8).into_iter().map(|(_, off)| off).collect();
    assert_eq!(off, ["remove 1 Townsfolk", "add 2 Outsiders"]);
    bag.toggle("Virgin");
    bag.toggle("Saint");
    bag.toggle("Butler");
    let who = "Choose who the Drunk thinks they are";
    assert_eq!(missing(&bag).as_deref(), Some(who));
    bag.believe("Drunk", "Mayor");
    assert_eq!(missing(&bag).as_deref(), Some("Choose 3 more bluffs"));
    for bluff in ["Slayer", "Soldier", "Recluse"] {
        bag.bluff(bluff);
    }
    assert_eq!(missing(&bag), None);
    assert_eq!(
        bag.notes(cast),
        ["The Baron swaps two Townsfolk for two Outsiders."]
    );
    // Whoever goes in the bag is no longer free to be believed in or claimed.
    bag.toggle("Mayor");
    bag.toggle("Slayer");
    assert!(bag.believes.is_empty());
    assert_eq!(bag.bluffs, ["Soldier", "Recluse"]);
}

#[test]
fn a_lunatic_believes_they_are_a_demon() {
    let cast = cast(ScriptName::BadMoonRising);
    let bag = bag(&["Lunatic", "Po"]);
    let beliefs = bag.beliefs(cast, "Lunatic");
    // Even the one who is in play.
    assert_eq!(beliefs.len(), 4);
    assert!(beliefs.iter().all(|c| c.category == CharacterType::Demon));
    let mut bag = bag;
    bag.believe("Lunatic", "Po");
    assert_eq!(bag.believes["Lunatic"], "Po");
}

#[test]
fn names_are_told_apart() {
    let table = Table::of(names("Maya Theo Sam"));
    assert_eq!(table.name("  Ana   Maria ", None).unwrap(), "Ana Maria");
    let taken = table.name("maya", None).unwrap_err();
    assert_eq!(taken, "Maya is already in seat 1. Add an initial.");
    assert_eq!(
        table.name("maya", Some(0)).unwrap(),
        "maya",
        "their own name"
    );
    assert_eq!(table.name(" ", None).unwrap_err(), "Type a name first.");
    let full = Table::of((1..=15).map(|i| i.to_string()).collect());
    assert!(full.name("Zoe", None).is_err() && full.name("Zoe", Some(3)).is_ok());
}

#[test]
fn moving_a_player_goes_the_shorter_way_round() {
    let mut table = Table::of(names("A B C D E F"));
    table.shift(0, 5);
    assert_eq!(table.names, names("F B C D E A"));
    table.shift(1, 3);
    assert_eq!(table.names, names("F C D B E A"));
    // With empty seats left there is no way round the end.
    let mut table = Table::of(names("A B C D E F"));
    table.seats = 8;
    table.shift(0, 5);
    assert_eq!(table.names, names("B C D E F A"));
}

#[test]
fn a_dealt_game_follows_names_and_seats_but_not_a_new_bag() {
    let table = Hosted::new("dealt", "trouble_brewing", &[], true);
    let mut plan = Plan::default();
    plan.table = Table::of(names("Maya Theo Priya Sam Jonah Elena Nora"));
    let cast = plan.cast();
    plan.bag_mut().fill(cast, 7);
    send(&table, plan.deal());
    let game = table.game();
    let id = Some(game.game_id);
    assert!(!plan.still_dealt(id));
    plan.was_dealt(game.game_id);
    assert!(plan.still_dealt(id) && plan.step == Step::Seats);
    let seated: Vec<&String> = game.players.iter().map(|p| &p.name).collect();
    assert_eq!(seated, plan.table.names.iter().collect::<Vec<_>>());
    assert_eq!(game.demon_bluffs.len(), 3);

    plan.has_seen("Theo");
    let mut renamed = plan.table.clone();
    renamed.names[1] = "Theodora".into();
    send(&table, plan.seat(renamed, id).expect("a new name"));
    let mut moved = plan.table.clone();
    moved.shift(1, 3);
    send(&table, plan.seat(moved, id).expect("new seats"));
    let game = table.game();
    let seated: Vec<&String> = game.players.iter().map(|p| &p.name).collect();
    assert_eq!(seated, plan.table.names.iter().collect::<Vec<_>>());
    assert_eq!(plan.waiting(), names("Maya Priya Sam Jonah Elena Nora"));

    // Another player, another bag, or another game needs another deal.
    let before = plan.clone();
    let mut more = plan.table.clone();
    more.add("Zoe".into());
    assert!(plan.seat(more, id).is_none() && !plan.still_dealt(id));
    let mut plan = before.clone();
    plan.bag_mut().toggle("Imp");
    assert!(!plan.still_dealt(id));
    // Other bluffs don't, but there have to be enough of them.
    let mut plan = before.clone();
    let old = plan.bag().bluffs[0].clone();
    plan.bag_mut().bluff(&old);
    assert!(plan.still_dealt(id) && !plan.reaches(Step::Seats, id));
    assert!(plan.claim(id).is_none());
    let bag = plan.bag();
    let mut free = bag.free(plan.cast()).into_iter();
    let new = free.find(|c| c.name != old && !bag.bluffs.contains(&c.name));
    plan.bag_mut().bluff(&new.unwrap().name);
    send(&table, plan.claim(id).expect("new bluffs"));
    assert!(plan.reaches(Step::Seats, id) && plan.claim(id).is_none());
    let bluffs = table.game().demon_bluffs;
    let bluffs: Vec<String> = bluffs.into_iter().map(|b| b.name).collect();
    assert_eq!(bluffs, plan.bag().bluffs);
    assert!(before.still_dealt(id) && !before.still_dealt(Some(Uuid::new_v4())));
}

#[test]
fn regulars_come_from_the_games_played() {
    let game = |players: &str| json!({ "players": names(players) });
    let list = json!({ "games": [
        { "players": [] },
        game("Zoe Ben Ana"),
        game("Ben cleo"),
    ] });
    let regulars = Regulars::from_games(&list);
    assert_eq!(regulars.last, names("Zoe Ben Ana"));
    assert_eq!(regulars.names, names("Ana Ben cleo Zoe"));
    assert_eq!(Regulars::from_games(&Value::Null), Regulars::default());
}

#[test]
fn a_plan_survives_a_restart() {
    let folder = common::Folder::new("plan");
    assert!(Plan::load(&folder.0).is_none());
    let mut plan = Plan::default();
    plan.table.add("Maya".into());
    plan.bag_mut().toggle("Imp");
    plan.save(&folder.0);
    assert_eq!(Plan::load(&folder.0), Some(plan));
    std::fs::write(folder.0.join("setup.json"), "{\"step\":").unwrap();
    assert!(Plan::load(&folder.0).is_none(), "damaged");
    Plan::forget(&folder.0);
}

#[test]
fn what_is_off_says_each_verb_once() {
    let cast = cast(TB);
    let mut bag = Bag::default();
    assert_eq!(
        bag.all_off(cast, 12),
        ["Add 7 Townsfolk", "2 Outsiders", "2 Minions", "1 Demon"]
    );
    for name in ["Poisoner", "Spy", "Scarlet Woman", "Imp"] {
        bag.toggle(name);
    }
    assert_eq!(
        bag.all_off(cast, 12),
        ["Add 7 Townsfolk", "2 Outsiders", "Remove 1 Minion"]
    );
}

#[test]
fn a_dealt_plan_follows_the_server() {
    let game = Uuid::new_v4();
    let mut plan = Plan::default();
    let names = |names: [&str; 5]| names.map(String::from).to_vec();
    plan.table = Table::of(names(["Ann", "Bo", "Cat", "Dan", "Eve"]));
    plan.was_dealt(game);
    plan.has_seen("Bo");
    plan.follow(names(["Ann", "Beau", "Cat", "Dan", "Eve"]), game);
    assert!(plan.still_dealt(Some(game)), "a new spelling elsewhere");
    assert_eq!(plan.waiting(), ["Ann", "Cat", "Dan", "Eve"]);
    plan.follow(names(["Beau", "Ann", "Cat", "Dan", "Eve"]), game);
    assert_eq!(plan.waiting(), ["Ann", "Cat", "Dan", "Eve"]);
    plan.follow(names(["Ann", "Bo", "Cat", "Dan", "Eve"]), Uuid::new_v4());
    assert_eq!(plan.table.names[0], "Beau", "another game's");
}
