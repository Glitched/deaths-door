//! What the night screen says and does, on real games from a hosted server.

mod common;

use common::Table;
use deaths_door::alignment::Alignment;
use deaths_door::night_info::NightStepOut;
use deaths_door::routes::game::GameStateBase;
use deaths_door::scripts::get_script_by_name;
use deaths_door_tablet::ui::turn::{
    Answer, Draft, Edit, Face, Part, Picks, Turn, basis, characters, picked,
};
use serde_json::json;

fn step<'a>(game: &'a GameStateBase, name: &str) -> &'a NightStepOut {
    let mut steps = game.night_steps.iter();
    steps.find(|s| s.step.name == name).unwrap()
}

fn choosing(game: &GameStateBase, names: &[&str]) -> Draft {
    let id = |name: &&str| game.players.iter().find(|p| p.name == *name).unwrap().id;
    Draft {
        picks: names.iter().map(id).collect(),
        ..Draft::default()
    }
}

fn told(turn: &Turn) -> &str {
    &turn.choices.iter().find(|c| c.on).unwrap().text
}

#[test]
fn every_choice_is_kept_the_right_way() {
    for (script, expected) in [
        (
            "trouble_brewing",
            "Butler reminder, Fortune Teller noted, Imp attack, Monk reminder, \
             Poisoner reminder, Ravenkeeper reminder",
        ),
        (
            "sects_and_violets",
            "Barber noted, Cerenovus reminder, Dreamer noted, Fang Gu attack, No Dashii attack, \
             Pit-Hag noted, Seamstress noted, Snake Charmer noted, Sweetheart reminder, \
             Vigormortis attack, Vortox attack, Witch reminder",
        ),
        (
            "bad_moon_rising",
            "Assassin attack, Chambermaid noted, Devil's Advocate reminder, Exorcist reminder, \
             Gambler noted, Godfather attack, Gossip attack, Innkeeper reminder, Moonchild attack, Po attack, \
             Professor noted, Pukka handover, Sailor noted, Shabaloth attack, Zombuul attack",
        ),
    ] {
        // One of everyone. Nobody is dealt the Drunk or the Lunatic.
        let everyone = &get_script_by_name(script).unwrap().characters;
        let names = everyone.iter().map(|c| c.name.as_str());
        let names = names.filter(|n| !["Drunk", "Lunatic"].contains(n));
        let players: Vec<(&str, &str)> = names.map(|name| (name, name)).collect();
        let mut found = Vec::new();
        for first in [true, false] {
            let name = format!("picks-{script}-{first}");
            let table = Table::new(&name, script, &players, first);
            let game = table.game();
            found.extend(game.night_steps.iter().filter_map(|step| {
                let how = match Picks::of(&game, step) {
                    Picks::None => return None,
                    Picks::Reminder(..) => "reminder",
                    Picks::Handover(_) => "handover",
                    Picks::Attack(_) => "attack",
                    Picks::Noted(_) => "noted",
                };
                Some(format!("{} {how}", step.step.name))
            }));
        }
        found.sort();
        found.dedup();
        assert_eq!(found.join(", "), expected);
    }
}

#[test]
fn protection_depends_on_who_attacks() {
    let players = [
        ("Ivy", "Imp"),
        ("Mo", "Monk"),
        ("Sam", "Soldier"),
        ("Pam", "Poisoner"),
        ("Cho", "Chef"),
    ];
    let table = Table::new("protection", "trouble_brewing", &players, false);
    table.mark("Cho", "Safe", "Mo");
    let game = table.game();
    let attacked = |game: &GameStateBase, name: &str| {
        let turn = Turn::new(game, step(game, "Imp"), &choosing(game, &[name]));
        turn.victims[0].1
    };
    assert!(!attacked(&game, "Cho"), "the Monk protects them");
    assert!(!attacked(&game, "Sam"), "the Soldier is safe");
    assert!(attacked(&game, "Mo"));

    table.mark("Mo", "Poisoned", "Pam");
    table.mark("Sam", "Poisoned", "Pam");
    let game = table.game();
    assert!(attacked(&game, "Cho"), "a poisoned Monk protects nobody");
    assert!(attacked(&game, "Sam"), "a poisoned Soldier isn't safe");

    // The storyteller has the last word.
    let mut draft = choosing(&game, &["Sam"]);
    draft.dies = vec![("Sam".into(), false)];
    let turn = Turn::new(&game, step(&game, "Imp"), &draft);
    assert_eq!(turn.victims, [("Sam".to_string(), false)]);
}

#[test]
fn someone_else_dies_when_the_mayor_is_spared() {
    let players = [
        ("Ivy", "Imp"),
        ("May", "Mayor"),
        ("Sam", "Soldier"),
        ("Pam", "Poisoner"),
        ("Cho", "Chef"),
        ("Mo", "Monk"),
    ];
    let table = Table::new("mayor", "trouble_brewing", &players, false);
    let kill = json!({ "name": "Mo", "is_alive": false });
    table.post("/players/set_alive", kill);
    let game = table.game();
    let id = |name: &str| game.players.iter().find(|p| p.name == name).unwrap().id;
    let imp = |game: &GameStateBase, draft: &Draft| Turn::new(game, step(game, "Imp"), draft);

    let mut draft = choosing(&game, &["May"]);
    let turn = imp(&game, &draft);
    assert_eq!(turn.victims, [("May".to_string(), true)]);
    assert!(turn.instead.is_none() && !turn.waiting);

    draft.dies = vec![("May".into(), false)];
    let turn = imp(&game, &draft);
    assert!(turn.is_stuck() && turn.waiting, "someone has to be chosen");

    let spared = ("May".to_string(), false);
    draft.instead = Some(id("Cho"));
    let turn = imp(&game, &draft);
    assert_eq!(turn.victims, [spared.clone(), ("Cho".to_string(), true)]);
    assert!(!turn.is_stuck() && !turn.waiting);

    // It is still the Imp's attack, so it can come to nothing.
    draft.instead = Some(id("Sam"));
    let turn = imp(&game, &draft);
    assert_eq!(turn.victims, [spared.clone(), ("Sam".to_string(), false)]);
    assert!(turn.instead.unwrap().effect.unwrap().contains("Soldier"));
    draft.instead = Some(id("Mo"));
    let turn = imp(&game, &draft);
    assert_eq!(turn.victims, [spared], "the dead can't die again");
    assert!(!turn.is_stuck() && !turn.waiting);

    // Neither a protected Mayor nor a poisoned one passes it on.
    draft.instead = None;
    table.mark("May", "Safe", "Mo");
    assert!(imp(&table.game(), &draft).instead.is_none());
    let body = json!({ "name": "May", "status_effect": "Safe", "source": "Mo" });
    table.post("/players/remove_status_effect", body);
    table.mark("May", "Poisoned", "Pam");
    assert!(imp(&table.game(), &draft).instead.is_none());
}

#[test]
fn bad_moon_rising_has_its_own_protection() {
    let players = [
        ("Ola", "Pukka"),
        ("Inn", "Innkeeper"),
        ("Abe", "Assassin"),
        ("Gus", "Gossip"),
        ("Tea", "Tea Lady"),
        ("Flo", "Fool"),
        ("Exo", "Exorcist"),
        ("Pro", "Professor"),
    ];
    let table = Table::new("protection-bmr", "bad_moon_rising", &players, false);
    table.mark("Pro", "Safe", "Inn");
    table.mark("Exo", "Poisoned", "Ola");
    let game = table.game();
    let dies = |who: &str, name: &str| {
        let turn = Turn::new(&game, step(&game, who), &choosing(&game, &[name]));
        turn.victims[0].1
    };
    // The Gossip has nobody behind it, but still kills.
    assert!(dies("Gossip", "Inn"));
    assert!(
        !dies("Gossip", "Pro"),
        "the Innkeeper protects from anything"
    );
    assert!(!dies("Gossip", "Flo"), "the Fool, and next to the Tea Lady");
    assert!(dies("Assassin", "Pro"), "nothing stops the Assassin");

    // The Pukka's last victim dies, not the one chosen now.
    let turn = Turn::new(&game, step(&game, "Pukka"), &Draft::default());
    assert!(turn.waiting && turn.victims.is_empty(), "nobody chosen yet");
    let turn = Turn::new(&game, step(&game, "Pukka"), &choosing(&game, &["Gus"]));
    assert_eq!(turn.victims, [("Exo".to_string(), true)]);
}

#[test]
fn the_professor_brings_back_only_townsfolk() {
    let players = [
        ("Pro", "Professor"),
        ("Gus", "Gossip"),
        ("Moo", "Moonchild"),
        ("Inn", "Innkeeper"),
        ("Ola", "Pukka"),
    ];
    let table = Table::new("professor", "bad_moon_rising", &players, false);
    for name in ["Gus", "Moo"] {
        table.post(
            "/players/set_alive",
            json!({ "name": name, "is_alive": false }),
        );
    }
    let game = table.game();
    let effect = |name: &str| {
        let turn = Turn::new(&game, step(&game, "Professor"), &choosing(&game, &[name]));
        turn.effect.unwrap()
    };
    assert!(effect("Gus").contains("live again"));
    assert!(effect("Moo").contains("stay dead"), "an Outsider");
    assert_eq!(effect("Inn"), "Inn is alive.");
}

#[test]
fn an_imp_who_chooses_themselves_passes_it_on() {
    let players = [
        ("Ivy", "Imp"),
        ("Pam", "Poisoner"),
        ("Scar", "Scarlet Woman"),
        ("Cho", "Chef"),
        ("Mo", "Monk"),
    ];
    let table = Table::new("starpass", "trouble_brewing", &players, false);
    let game = table.game();
    let turn = Turn::new(&game, step(&game, "Imp"), &choosing(&game, &["Ivy"]));
    assert_eq!(turn.heir.as_deref(), Some("Scar"), "it has to be them");

    table.post(
        "/players/set_alive",
        json!({ "name": "Cho", "is_alive": false }),
    );
    let game = table.game();
    let turn = Turn::new(&game, step(&game, "Imp"), &choosing(&game, &["Ivy"]));
    assert_eq!(turn.heirs, ["Pam", "Scar"], "with four alive, you choose");
    assert!(turn.waiting && turn.heir.is_none());
}

#[test]
fn answers_start_true_and_follow_the_game() {
    let players = [
        ("Erin", "Empath"),
        ("Ivy", "Imp"),
        ("Cho", "Chef"),
        ("Pam", "Poisoner"),
        ("Fae", "Fortune Teller"),
    ];
    let table = Table::new("answers", "trouble_brewing", &players, true);
    let game = table.game();
    let empath = step(&game, "Empath");
    assert_eq!(told(&Turn::new(&game, empath, &Draft::default())), "1");

    // A false answer stands, but not without a warning.
    let lie = Draft {
        answer: Some((basis(empath, &[]).unwrap(), Answer::Number(0))),
        ..Draft::default()
    };
    let turn = Turn::new(&game, empath, &lie);
    assert_eq!(told(&turn), "0");
    assert!(turn.warning.unwrap().contains("should be true"));

    // Once the true answer changes, it was an answer to something else.
    table.post(
        "/players/set_alignment",
        json!({ "name": "Fae", "alignment": "evil" }),
    );
    let game = table.game();
    let turn = Turn::new(&game, step(&game, "Empath"), &lie);
    assert_eq!(told(&turn), "2");
    assert_eq!(turn.warning, None);

    table.mark("Erin", "Poisoned", "Pam");
    let game = table.game();
    let turn = Turn::new(&game, step(&game, "Empath"), &Draft::default());
    assert_eq!(told(&turn), "2", "a lie is never chosen for you");
    assert!(turn.warning.unwrap().starts_with("Poisoned."));
}

#[test]
fn answers_that_depend_on_picks_are_worked_out() {
    let players = [
        ("Dee", "Dreamer"),
        ("Sea", "Seamstress"),
        ("Wit", "Witch"),
        ("Fan", "Fang Gu"),
        ("Clo", "Clockmaker"),
    ];
    let table = Table::new("picks", "sects_and_violets", &players, true);
    let game = table.game();
    let answer = |who: &str, names: &[&str]| {
        let turn = Turn::new(&game, step(&game, who), &choosing(&game, names));
        told(&turn).to_string()
    };
    assert_eq!(answer("Seamstress", &["Wit", "Fan"]), "Yes");
    assert_eq!(answer("Seamstress", &["Wit", "Clo"]), "No");

    for chosen in ["Wit", "Clo"] {
        let dreamer = step(&game, "Dreamer");
        let draft = choosing(&game, &[chosen]);
        let turn = Turn::new(&game, dreamer, &draft);
        let Some(Face::Card(parts)) = turn.faces.first() else {
            panic!("no card for {chosen}")
        };
        let Some(Part::Characters { characters, .. }) = parts.last() else {
            panic!("no characters on it")
        };
        let sides: Vec<_> = characters.iter().map(|c| c.alignment).collect();
        assert_eq!(
            sides,
            [Alignment::Good, Alignment::Evil],
            "good comes first"
        );
        let truth = game.players.iter().find(|p| p.name == chosen).unwrap();
        assert!(characters.iter().any(|c| c.name == truth.true_character));
        assert_eq!(picked(&game, dreamer, &draft), [chosen]);
    }
}

#[test]
fn a_vortox_makes_every_answer_false() {
    let players = [
        ("Clo", "Clockmaker"),
        ("Vic", "Vortox"),
        ("Wit", "Witch"),
        ("Dee", "Dreamer"),
        ("Sea", "Seamstress"),
    ];
    let table = Table::new("vortox", "sects_and_violets", &players, true);
    let game = table.game();
    let turn = Turn::new(&game, step(&game, "Clockmaker"), &Draft::default());
    let shown = turn.choices.iter().find(|c| c.on).unwrap();
    assert_eq!(shown.note, "False");
    let turn = Turn::new(&game, step(&game, "Dreamer"), &choosing(&game, &["Sea"]));
    let shown = format!("{:?}", turn.faces);
    assert!(!shown.contains("name: \"Seamstress\""), "neither is true");
}

/// Who may get each reminder that sets up `name`'s step.
fn can(game: &GameStateBase, name: &str) -> Vec<String> {
    let turn = Turn::new(game, step(game, name), &Draft::default());
    let marks = turn.marks.iter();
    marks.map(|mark| mark.can.join(" ")).collect()
}

#[test]
fn only_players_who_fit_can_be_marked() {
    let players = [
        ("Ann", "Washerwoman"),
        ("Bo", "Librarian"),
        ("Cy", "Investigator"),
        ("Di", "Fortune Teller"),
        ("Ed", "Recluse"),
        ("Flo", "Saint"),
        ("Gus", "Spy"),
        ("Hal", "Baron"),
        ("Ida", "Imp"),
    ];
    let table = Table::new("fitting", "trouble_brewing", &players, true);
    let game = table.game();
    // Never the one who is told. The Spy may show as good, the Recluse as evil.
    let all = "Ann Bo Cy Di Ed Flo Gus Hal Ida";
    assert_eq!(can(&game, "Washerwoman")[0], "Bo Cy Di Gus");
    assert_eq!(can(&game, "Librarian")[0], "Ed Flo Gus");
    assert_eq!(can(&game, "Librarian")[1], all.replace("Bo ", ""));
    assert_eq!(can(&game, "Investigator")[0], "Ed Gus Hal");
    assert_eq!(can(&game, "Fortune Teller")[0], "Ann Bo Cy Di Ed Flo");

    // The server agrees about everyone.
    let right = "Librarian's Outsider";
    table.mark("Ann", "Librarian's Wrong", "Bo");
    for (name, _) in players
        .iter()
        .filter(|(name, _)| !["Ann", "Bo"].contains(name))
    {
        table.mark(name, right, "Bo");
        let game = table.game();
        let fits = step(&game, "Librarian").missing.is_none();
        let can = can(&game, "Librarian")[0].contains(name);
        assert_eq!(fits, can, "{name}");
        let body = json!({ "name": name, "status_effect": right, "source": "Bo" });
        table.post("/players/remove_status_effect", body);
    }

    // Whoever is the Outsider can't also be the wrong one.
    table.mark("Flo", right, "Bo");
    assert!(!can(&table.game(), "Librarian")[1].contains("Flo"));

    // Poisoned, they may be told anything, and a poisoned Spy shows as they are.
    table.mark("Bo", "Poisoned", "Hal");
    table.mark("Gus", "Poisoned", "Hal");
    let game = table.game();
    assert_eq!(can(&game, "Librarian")[0], all.replace("Bo ", ""));
    assert_eq!(can(&game, "Washerwoman")[0], "Bo Cy Di");
}

#[test]
fn a_librarian_without_outsiders_needs_nothing_chosen() {
    let mut players = vec![("Ann", "Librarian"), ("Bo", "Chef"), ("Cy", "Imp")];
    let turn = |name, players: &[(&str, &str)]| {
        let game = Table::new(name, "trouble_brewing", players, true).game();
        Turn::new(&game, step(&game, "Librarian"), &Draft::default())
    };
    let nobody = turn("no-outsiders", &players);
    assert!(nobody.marks.is_empty() && !nobody.waiting && nobody.must_show);
    // The Spy could be shown as one, if the storyteller likes.
    players.push(("Di", "Spy"));
    let spy = turn("only-a-spy", &players);
    assert_eq!(spy.marks[0].can, ["Di"]);
    assert!(!spy.waiting && spy.marks.iter().all(|m| !m.active));
}

#[test]
fn one_of_those_chosen_gets_drunk() {
    let players = [
        ("Ann", "Sailor"),
        ("Bo", "Innkeeper"),
        ("Cy", "Grandmother"),
        ("Di", "Godfather"),
        ("Ed", "Pukka"),
    ];
    let table = Table::new("drunk-one", "bad_moon_rising", &players, true);
    let game = table.game();
    let turn = Turn::new(&game, step(&game, "Sailor"), &choosing(&game, &["Cy"]));
    assert_eq!(turn.marks[0].can, ["Cy", "Ann"]);
    assert_eq!(can(&game, "Grandmother")[0], "Ann Bo");
}

#[test]
fn nobody_can_be_chosen_against_the_rules() {
    let barred = |table: &Table, name: &str| {
        let game = table.game();
        let turn = Turn::new(&game, step(&game, name), &Draft::default());
        let all = game.players.iter().filter(|p| !turn.takes(&p.name));
        all.map(|p| p.name.as_str()).collect::<Vec<_>>().join(" ")
    };
    let kill = |table: &Table, name: &str| {
        let dead = json!({ "name": name, "is_alive": false });
        table.post("/players/set_alive", dead);
    };

    let players = [
        ("Ann", "Monk"),
        ("Bo", "Butler"),
        ("Cy", "Poisoner"),
        ("Di", "Imp"),
    ];
    let table = Table::new("barred-tb", "trouble_brewing", &players, false);
    kill(&table, "Cy");
    assert_eq!(barred(&table, "Monk"), "Ann");
    assert_eq!(barred(&table, "Butler"), "Bo");
    // Choosing themself is how the Imp passes it on.
    assert_eq!(barred(&table, "Imp"), "");

    let players = [
        ("Ann", "Dreamer"),
        ("Bo", "Seamstress"),
        ("Cy", "Snake Charmer"),
        ("Di", "Vortox"),
        ("Ed", "Clockmaker"),
    ];
    let table = Table::new("barred-snv", "sects_and_violets", &players, false);
    let traveler = json!({ "name": "Flo", "traveler": "Butcher", "alignment": "good" });
    table.post("/players/add_traveler", traveler);
    kill(&table, "Ed");
    assert_eq!(barred(&table, "Dreamer"), "Ann Flo");
    assert_eq!(barred(&table, "Seamstress"), "Bo");
    assert_eq!(barred(&table, "Snake Charmer"), "Ed");

    let players = [
        ("Ann", "Chambermaid"),
        ("Bo", "Sailor"),
        ("Cy", "Professor"),
        ("Di", "Exorcist"),
        ("Ed", "Devil's Advocate"),
        ("Flo", "Pukka"),
        ("Gus", "Gambler"),
    ];
    let table = Table::new("barred-bmr", "bad_moon_rising", &players, false);
    kill(&table, "Gus");
    table.mark("Flo", "Chosen Last Night", "Di");
    assert_eq!(barred(&table, "Chambermaid"), "Ann Gus");
    assert_eq!(barred(&table, "Sailor"), "Gus");
    assert_eq!(barred(&table, "Devil's Advocate"), "Gus");
    assert_eq!(barred(&table, "Professor"), "Ann Bo Cy Di Ed Flo");
    assert_eq!(barred(&table, "Exorcist"), "Flo");

    // One chosen who no longer fits can still be taken back.
    let game = table.game();
    let turn = Turn::new(&game, step(&game, "Professor"), &choosing(&game, &["Ann"]));
    assert!(turn.takes(&"Ann".into()) && !turn.takes(&"Bo".into()));
}

#[test]
fn bluffs_are_characters_somebody_could_claim_to_be() {
    let players = [
        ("Ann", "Imp"),
        ("Bo", "Chef"),
        ("Cy", "Saint"),
        ("Di", "Baron"),
        ("Ed", "Monk"),
    ];
    let game = Table::new("bluffs", "trouble_brewing", &players, true).game();
    let bluffs = characters(&game, Edit::Bluffs);
    let bluffs: Vec<&str> = bluffs.iter().map(|c| c.name.as_str()).collect();
    assert!(bluffs.contains(&"Mayor") && bluffs.contains(&"Recluse"));
    // Taken, evil, or unaware of who they are.
    for out in ["Chef", "Saint", "Spy", "Drunk"] {
        assert!(!bluffs.contains(&out), "{out}");
    }
}

#[test]
fn a_recluse_can_be_shown_as_any_minion() {
    let players = [
        ("Inv", "Investigator"),
        ("Rex", "Recluse"),
        ("Cho", "Chef"),
        ("Pam", "Poisoner"),
        ("Ivy", "Imp"),
    ];
    let table = Table::new("recluse", "trouble_brewing", &players, true);
    table.mark("Rex", "Investigator's Minion", "Inv");
    table.mark("Cho", "Investigator's Wrong", "Inv");
    let game = table.game();
    let investigator = step(&game, "Investigator");
    let turn = Turn::new(&game, investigator, &Draft::default());
    assert!(
        turn.waiting && turn.faces.is_empty(),
        "which one is up to you"
    );
    assert_eq!(turn.edit, Some(Edit::Character));
    let draft = Draft {
        answer: Some((
            basis(investigator, &[]).unwrap(),
            Answer::Character("Baron".into()),
        )),
        ..Draft::default()
    };
    let turn = Turn::new(&game, investigator, &draft);
    assert!(!turn.waiting && turn.next_face(&draft).is_some());
    assert_eq!(turn.record.as_deref(), Some("Rex or Cho as the Baron"));
}

#[test]
fn a_poisoned_librarian_can_be_told_there_are_no_outsiders() {
    let players = [
        ("Bo", "Librarian"),
        ("Flo", "Saint"),
        ("Pam", "Poisoner"),
        ("Ivy", "Imp"),
    ];
    let table = Table::new("no-outsiders-lie", "trouble_brewing", &players, true);
    let sober = Turn::new(
        &table.game(),
        step(&table.game(), "Librarian"),
        &Draft::default(),
    );
    assert!(sober.choices.is_empty() && sober.waiting);
    table.mark("Bo", "Poisoned", "Pam");
    let game = table.game();
    let librarian = step(&game, "Librarian");
    let turn = Turn::new(&game, librarian, &Draft::default());
    assert!(turn.waiting && turn.choices.iter().all(|c| !c.on));
    let draft = Draft {
        answer: Some((basis(librarian, &[]).unwrap(), Answer::NoneInPlay)),
        ..Draft::default()
    };
    let turn = Turn::new(&game, librarian, &draft);
    assert!(!turn.waiting && turn.next_face(&draft).is_some());
}

#[test]
fn numbers_say_whether_anything_explains_them() {
    let players = [
        ("Cho", "Chef"),
        ("Ivy", "Imp"),
        ("Rex", "Recluse"),
        ("Mo", "Monk"),
        ("Sam", "Soldier"),
    ];
    let table = Table::new("explained", "trouble_brewing", &players, true);
    let game = table.game();
    let chef = step(&game, "Chef");
    let notes = |turn: &Turn| turn.choices.iter().map(|c| c.note).collect::<Vec<_>>();
    let turn = Turn::new(&game, chef, &Draft::default());
    assert_eq!(notes(&turn), ["True", "Allowed", "False"]);
    let draft = Draft {
        answer: Some((basis(chef, &[]).unwrap(), Answer::Number(2))),
        ..Draft::default()
    };
    assert!(Turn::new(&game, chef, &draft).warning.is_some());
}

#[test]
fn a_vortox_never_gives_itself_away() {
    let players = [
        ("Clo", "Clockmaker"),
        ("Dee", "Dreamer"),
        ("Vic", "Vortox"),
        ("Sea", "Seamstress"),
        ("Wit", "Witch"),
    ];
    let table = Table::new("vortox-lie", "sects_and_violets", &players, true);
    table.mark("Clo", "Poisoned", "Vic");
    let game = table.game();
    let turn = Turn::new(&game, step(&game, "Clockmaker"), &Draft::default());
    assert_ne!(told(&turn), "0", "a Minion is always some steps away");
    assert!(turn.warning.unwrap().contains("has to be false"));
}

#[test]
fn only_an_imp_who_chose_themselves_is_followed_by_any_minion() {
    let players = [
        ("Ivy", "Imp"),
        ("May", "Mayor"),
        ("Pam", "Poisoner"),
        ("Cho", "Chef"),
        ("Mo", "Monk"),
    ];
    let table = Table::new("mayor-imp", "trouble_brewing", &players, false);
    let game = table.game();
    let mut draft = choosing(&game, &["May"]);
    draft.dies = vec![("May".into(), false)];
    draft.instead = game.players.iter().find(|p| p.name == "Ivy").map(|p| p.id);
    let turn = Turn::new(&game, step(&game, "Imp"), &draft);
    assert!(turn.victims.contains(&("Ivy".to_string(), true)));
    assert!(turn.heirs.is_empty() && !turn.waiting);
}
