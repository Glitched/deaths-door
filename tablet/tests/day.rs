//! What the day's screens work out, on real games from a hosted server.

mod common;

use common::Table;
use deaths_door::game_state::{ExecutionResult, NominationOutcome};
use deaths_door_tablet::ui::today::{
    Choice, Count, Page, Today, View, advice, by_the_rules, consequences, fates, minstrel_plays,
    notes, order, read_aloud, shot_kills, spends_fool, spends_virgin, standing_note, takes_over,
    virgin_strikes, was_needed, witch_strikes,
};
use serde_json::json;

const TOWN: [(&str, &str); 8] = [
    ("Maya", "Empath"),
    ("Theo", "Poisoner"),
    ("Priya", "Slayer"),
    ("Sam", "Chef"),
    ("Jonah", "Imp"),
    ("Aisha", "Butler"),
    ("Ben", "Scarlet Woman"),
    ("Diego", "Virgin"),
];

fn morning(name: &str) -> Table {
    let table = Table::new(name, "trouble_brewing", &TOWN, true);
    table.post("/game/day/begin", json!({}));
    table
}

fn vote(table: &Table, by: &str, who: &str, voters: &[&str]) {
    table.post(
        "/game/nominations",
        json!({ "player_name": who, "nominator": by, "voters": voters }),
    );
}

fn count(who: &str, voters: &[&str]) -> Today {
    let mut today = Today::default();
    today.who = Some(who.into());
    today.voters = voters.iter().map(|name| name.to_string()).collect();
    today
}

#[test]
fn a_count_goes_clockwise_and_ends_with_the_nominee() {
    let table = morning("clockwise");
    let game = table.game();
    let today = count("Priya", &[]);
    let expected = [
        "Sam", "Jonah", "Aisha", "Ben", "Diego", "Maya", "Theo", "Priya",
    ];
    assert_eq!(order(&game, &today), expected);

    // The dead are asked while they have their vote.
    table.post(
        "/players/set_alive",
        json!({ "name": "Sam", "is_alive": false }),
    );
    assert_eq!(order(&table.game(), &today)[0], "Sam");
    table.post(
        "/players/set_has_used_dead_vote",
        json!({ "name": "Sam", "has_used_dead_vote": true }),
    );
    assert_eq!(order(&table.game(), &today)[0], "Jonah");
}

#[test]
fn a_count_says_what_it_comes_to() {
    let table = morning("missing");
    let game = table.game();
    let said = |voters: &[&str]| {
        let count = Count::new(&game, &count("Theo", voters));
        (count.status, count.button)
    };
    let record = "Record the vote".to_string();
    let start = said(&[]);
    assert_eq!(start.0, "4 more votes put Theo on the block.");
    assert_eq!(start.1, record);
    let three = said(&["Priya", "Sam", "Jonah"]);
    assert_eq!(three.0, "1 more vote puts Theo on the block.");
    let four = said(&["Priya", "Sam", "Jonah", "Ben"]);
    assert_eq!(four.0, "Enough to put Theo on the block.");
    assert_eq!(four.1, "Put Theo on the block");

    vote(&table, "Maya", "Sam", &["Maya", "Priya", "Sam", "Diego"]);
    let game = table.game();
    let all = ["Priya", "Sam", "Jonah", "Aisha", "Ben"];
    let level = Count::new(&game, &count("Theo", &all[..4]));
    assert_eq!(level.needed, 5);
    assert_eq!(
        level.status,
        "Level with Sam, which empties the block. One more puts Theo on the block."
    );
    assert_eq!(level.button, "Empty the block");
    assert_eq!(level.outcome, NominationOutcome::TieBlockEmptied);
    let beaten = Count::new(&game, &count("Theo", &all));
    assert_eq!(
        beaten.status,
        "Enough to put Theo on the block. Sam comes off it."
    );
}

#[test]
fn the_butler_needs_their_master() {
    let table = morning("butler");
    table.mark("Maya", "Butler's Master", "Aisha");
    let game = table.game();
    let warned = |voters: &[&str]| Count::new(&game, &count("Theo", voters)).butler;
    assert_eq!(warned(&["Aisha", "Maya"]), None);
    assert_eq!(warned(&["Aisha"]), Some(("Aisha".into(), "Maya".into())));
    table.mark("Aisha", "Poisoned", "Theo");
    let game = table.game();
    assert_eq!(Count::new(&game, &count("Theo", &["Aisha"])).butler, None);
}

#[test]
fn sundown_follows_the_votes() {
    let table = morning("sundown");
    let (choice, why) = advice(&table.game());
    assert_eq!(choice, Choice::Nobody);
    assert_eq!(why, "There were no nominations today.");
    vote(&table, "Maya", "Sam", &["Maya", "Priya", "Sam", "Diego"]);
    vote(&table, "Sam", "Theo", &["Maya"]);
    let game = table.game();
    let (choice, why) = advice(&game);
    assert_eq!(choice, Choice::Player("Sam".into()));
    assert_eq!(why, "Sam has the most votes, 4, and 4 were needed.");
    let [sam, theo] = game.nominations_today.as_slice() else {
        panic!("two nominations")
    };
    assert_eq!(standing_note(&game, sam), "On the block");
    assert_eq!(standing_note(&game, theo), "Not enough");
    assert_eq!((was_needed(&game, sam), was_needed(&game, theo)), (4, 5));
    vote(&table, "Theo", "Maya", &["Theo", "Jonah", "Ben", "Aisha"]);
    let game = table.game();
    let (choice, why) = advice(&game);
    assert_eq!(choice, Choice::Nobody);
    assert_eq!(why, "Sam and Maya tied on 4 votes.");
}

#[test]
fn only_a_townsfolk_dies_for_the_virgin() {
    let table = morning("virgin");
    let game = table.game();
    assert!(virgin_strikes(&game, "Maya", "Diego"));
    assert!(!virgin_strikes(&game, "Theo", "Diego"));
    assert!(!virgin_strikes(&game, "Maya", "Sam"));
    // The Drunk only thinks they are a Townsfolk.
    table.post(
        "/players/add_status_effect",
        json!({ "name": "Sam", "status_effect": "Is the Drunk" }),
    );
    assert!(!virgin_strikes(&table.game(), "Sam", "Diego"));
    // Being nominated while poisoned still uses it up.
    table.mark("Diego", "Poisoned", "Theo");
    let game = table.game();
    assert!(!virgin_strikes(&game, "Maya", "Diego") && spends_virgin(&game, "Diego"));
    table.mark("Diego", "No Ability", "Diego");
    assert!(!spends_virgin(&table.game(), "Diego"));
}

#[test]
fn a_sober_scarlet_woman_takes_over_from_five_alive() {
    let table = morning("scarlet");
    let takes = |dying| takes_over(&table.game(), dying);
    assert_eq!(takes("Jonah"), Some(("Ben".into(), "Imp".into())));
    assert_eq!(takes("Theo"), None);
    let kill = |name| {
        table.post(
            "/players/set_alive",
            json!({ "name": name, "is_alive": false }),
        );
    };
    ["Maya", "Sam", "Aisha"].into_iter().for_each(kill);
    assert!(takes("Jonah").is_some(), "five are alive");
    kill("Diego");
    assert_eq!(takes("Jonah"), None, "four are");
    table.post(
        "/players/set_alive",
        json!({ "name": "Diego", "is_alive": true }),
    );
    table.mark("Ben", "Poisoned", "Theo");
    assert_eq!(takes("Jonah"), None, "poisoned");
}

#[test]
fn only_a_real_shot_at_the_demon_kills() {
    let table = morning("slayer");
    let game = table.game();
    assert!(shot_kills(&game, "Priya", "Jonah"));
    assert!(!shot_kills(&game, "Priya", "Ben"));
    assert!(!shot_kills(&game, "Maya", "Jonah"));
    table.mark("Priya", "No Ability", "Priya");
    assert!(!shot_kills(&table.game(), "Priya", "Jonah"));
}

#[test]
fn dawn_tells_the_deaths_one_at_a_time() {
    let table = Table::new("dawn", "trouble_brewing", &TOWN, false);
    for name in ["Maya", "Sam"] {
        table.post(
            "/players/set_alive",
            json!({ "name": name, "is_alive": false }),
        );
    }
    table.post("/game/day/begin", json!({}));
    let state = table.state();
    let mut today = Today::morning(7);
    assert_eq!(today.page(&state), Page::Dawn);
    let first = read_aloud(&state.base, &today);
    assert!(first.starts_with("Open your eyes, everyone. ") && first.contains("Maya"));
    table.post("/game/day/announce_death", json!({ "player_name": "Maya" }));
    today.announced("Maya".into());
    assert!(read_aloud(&table.game(), &today).starts_with("That is not all. "));
    table.post("/game/day/announce_death", json!({ "player_name": "Sam" }));
    today.announced("Sam".into());
    assert_eq!(
        read_aloud(&table.game(), &today),
        "Maya and Sam are dead. They can still talk, and each of them has one vote left. \
         Six of you are alive, so it takes three votes to execute."
    );
    today.view = View::Town;
    assert_eq!(today.page(&table.state()), Page::Town);
    table.post("/game/day/end", json!({}));
    assert_eq!(today.page(&table.state()), Page::Result);
}

#[test]
fn an_ending_waits_for_every_death_to_be_announced() {
    let table = Table::new("ending", "trouble_brewing", &TOWN, false);
    table.post(
        "/players/set_alive",
        json!({ "name": "Jonah", "is_alive": false }),
    );
    table.post("/game/day/begin", json!({}));
    let mut today = Today::morning(1);
    assert_eq!(today.ending(&table.game()), None);
    table.post(
        "/game/day/announce_death",
        json!({ "player_name": "Jonah" }),
    );
    let game = table.game();
    assert_eq!(
        today.ending(&game),
        Some(("The Demon is dead.", "Good wins"))
    );
    today.kept_playing = Some("The Demon is dead.".into());
    assert_eq!(today.ending(&game), None);
}

#[test]
fn a_chance_to_survive_depends_on_the_script_alone() {
    let table = morning("fates");
    assert!(fates(&table.game()).is_empty());
    let moon = Table::new("moon", "bad_moon_rising", &[("Ann", "Pukka")], true);
    assert_eq!(
        fates(&moon.game()).len(),
        3,
        "even with nobody who could save them"
    );
}

#[test]
fn the_morning_notes_leave_out_what_no_longer_counts() {
    let table = morning("notes");
    table.mark("Maya", "Butler's Master", "Aisha");
    table.mark("Maya", "Poisoned", "Theo");
    let game = table.game();
    let names = |notes: Vec<(&deaths_door::player::PlayerOut, String)>| -> Vec<String> {
        notes
            .into_iter()
            .map(|(p, note)| format!("{}: {note}", p.name))
            .collect()
    };
    let told = names(notes(&game));
    assert_eq!(told[0], "Maya: Poisoned until dusk.");
    assert_eq!(told[1], "Aisha: Butler. May only vote if Maya votes.");
    assert!(told[2].starts_with("Diego: Virgin, not nominated yet."));
    table.mark("Diego", "No Ability", "Diego");
    assert_eq!(notes(&table.game()).len(), 2);
}

#[test]
fn a_reminder_from_a_poisoned_witch_does_nothing() {
    let town = [
        ("Wes", "Witch"),
        ("Vic", "Vortox"),
        ("Oz", "Oracle"),
        ("Sid", "Sage"),
        ("Kim", "Klutz"),
    ];
    let table = Table::new("witch", "sects_and_violets", &town, true);
    table.mark("Oz", "Cursed", "Wes");
    table.post("/game/day/begin", json!({}));
    assert!(witch_strikes(&table.game(), "Oz"));
    assert!(!witch_strikes(&table.game(), "Sid"));
    let told = notes(&table.game())
        .iter()
        .map(|(p, note)| format!("{}: {note}", p.name))
        .collect::<Vec<_>>();
    assert!(told.contains(&"Oz: Cursed. Dies on nominating anyone today.".to_string()));

    // The curse is gone with three left, and does nothing from a drunk Witch.
    table.mark("Wes", "Poisoned", "Vic");
    assert!(!witch_strikes(&table.game(), "Oz"));
    let healthy = json!({ "name": "Wes", "status_effect": "Poisoned" });
    table.post("/players/remove_status_effect", healthy);
    for name in ["Sid", "Kim"] {
        let dead = json!({ "name": name, "is_alive": false });
        table.post("/players/set_alive", dead);
    }
    assert!(!witch_strikes(&table.game(), "Oz"));
    let game = table.game();
    let klutz = notes(&game).into_iter().find(|(p, _)| p.name == "Kim");
    assert!(klutz.unwrap().1.starts_with("Klutz. Now chooses"));
}

#[test]
fn an_execution_follows_the_reminders() {
    let town = [
        ("Ann", "Devil's Advocate"),
        ("Zed", "Zombuul"),
        ("Fay", "Fool"),
        ("Min", "Minstrel"),
        ("Gil", "Gambler"),
        ("Pat", "Pacifist"),
    ];
    let table = Table::new("rules", "bad_moon_rising", &town, true);
    table.mark("Gil", "Survives Execution", "Ann");
    table.post("/game/day/begin", json!({}));
    let game = table.game();
    let result = |name: &str| by_the_rules(&game, name).0;
    assert_eq!(result("Gil"), ExecutionResult::Survived);
    assert_eq!(result("Fay"), ExecutionResult::Survived);
    assert_eq!(result("Zed"), ExecutionResult::AppearsDead);
    assert_eq!(result("Ann"), ExecutionResult::Died);
    assert!(spends_fool(&game, "Fay") && !spends_fool(&game, "Gil"));
    assert_eq!(minstrel_plays(&game, "Ann"), Some("Min"));
    assert_eq!(minstrel_plays(&game, "Pat"), None);
    let pat = consequences(&game, "Min");
    assert_eq!(
        pat,
        ["Min dies.", "Pat is the Pacifist, so they might survive."]
    );

    table.mark("Fay", "No Ability", "Fay");
    table.mark("Ann", "Poisoned", "Zed");
    let game = table.game();
    assert_eq!(by_the_rules(&game, "Fay").0, ExecutionResult::Died);
    assert_eq!(by_the_rules(&game, "Gil").0, ExecutionResult::Died);
}

#[test]
fn dawn_says_who_is_alive_again() {
    let table = morning("again");
    let mut today = Today::morning(1);
    today.back = vec!["Sam".into()];
    let read = read_aloud(&table.game(), &today);
    assert!(
        read.contains("Sam is alive again. Eight of you are alive"),
        "{read}"
    );
}
