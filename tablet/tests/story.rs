//! How a game is told back, and what going back in it would change, on real
//! games from a hosted server.

mod common;

use common::Table;
use deaths_door_tablet::ui::story::Story;
use serde_json::json;

const TOWN: [(&str, &str); 9] = [
    ("Maya", "Empath"),
    ("Theo", "Poisoner"),
    ("Priya", "Monk"),
    ("Sam", "Chef"),
    ("Jonah", "Imp"),
    ("Elena", "Fortune Teller"),
    ("Aisha", "Butler"),
    ("Ben", "Scarlet Woman"),
    ("Nora", "Ravenkeeper"),
];

fn step(table: &Table, step: &str) {
    table.post("/game/night/phase/step", json!({ "step": step }));
}

fn shown(table: &Table, step: &str, player: &str, shown: &str) {
    let body = json!({ "step": step, "players": [player], "shown": shown });
    table.post("/game/night/shown", body);
}

fn kill(table: &Table, name: &str) {
    table.post(
        "/players/set_alive",
        json!({ "name": name, "is_alive": false }),
    );
}

fn vote(table: &Table, by: &str, who: &str, voters: &[&str]) {
    let vote = json!({ "player_name": who, "nominator": by, "voters": voters });
    table.post("/game/nominations", vote);
}

/// Each day and night with what it says.
fn told(story: &Story) -> Vec<(String, Vec<String>)> {
    let parts = story.parts.iter();
    parts
        .map(|part| {
            let things = part.things.clone().map(|i| story.text(i, false));
            (part.name(), things.collect())
        })
        .collect()
}

/// Two nights and two days, up to a vote.
fn played(name: &str) -> Table {
    let table = Table::new(name, "trouble_brewing", &TOWN, true);
    step(&table, "Poisoner");
    table.mark("Maya", "Poisoned", "Theo");
    step(&table, "Empath");
    shown(&table, "Empath", "Maya", "1");
    step(&table, "Fortune Teller");
    table.mark("Priya", "Fortune Teller's Red Herring", "Elena");
    shown(&table, "Fortune Teller", "Elena", "no for Maya and Ben");
    step(&table, "Butler");
    table.mark("Priya", "Butler's Master", "Aisha");
    table.post("/game/day/begin", json!({}));
    vote(
        &table,
        "Elena",
        "Sam",
        &["Maya", "Elena", "Theo", "Aisha", "Ben"],
    );
    table.post("/game/day/end", json!({}));
    table.post("/game/night/begin", json!({}));
    step(&table, "Imp");
    kill(&table, "Nora");
    step(&table, "Ravenkeeper");
    shown(&table, "Ravenkeeper", "Nora", "Ben as the Scarlet Woman");
    table.post("/game/day/begin", json!({}));
    table.post("/game/day/announce_death", json!({ "player_name": "Nora" }));
    table.mark("Maya", "Poisoned", "Theo");
    vote(&table, "Elena", "Theo", &["Elena", "Priya", "Sam"]);
    vote(&table, "Priya", "Ben", &["Maya", "Priya", "Jonah", "Elena"]);
    table
}

#[test]
fn a_game_is_told_in_the_storytellers_words() {
    let story = played("told").story();
    let expected = [
        (
            "Night 1",
            vec![
                "Everyone got a character. The first night began.",
                "Theo poisoned Maya.",
                "Maya was told 1.",
                "Priya got the reminder “Red herring”.",
                "Elena chose Maya and Ben. Told no.",
                "Aisha chose Priya as their master.",
            ],
        ),
        (
            "Day 1",
            vec![
                "Day 1 began. Nobody had died.",
                "Elena nominated Sam. 5 votes, on the block.",
                "Sam was executed.",
            ],
        ),
        (
            "Night 2",
            vec![
                "Night 2 began.",
                "Jonah killed Nora.",
                "Nora was shown Ben as the Scarlet Woman.",
            ],
        ),
        (
            "Day 2",
            vec![
                "Day 2 began.",
                "Nora’s death was announced.",
                "Maya got the reminder “Poisoned”.",
                "Elena nominated Theo. 3 votes, 4 needed.",
                "Priya nominated Ben. 4 votes, on the block.",
            ],
        ),
    ];
    let expected = expected.map(|(part, things)| {
        let things: Vec<String> = things.into_iter().map(String::from).collect();
        (part.to_string(), things)
    });
    assert_eq!(told(&story), expected);
}

#[test]
fn nothing_secret_shows_while_the_town_may_look() {
    let story = played("covered").story();
    assert!(story.by_day());
    let all: Vec<String> = (0..story.things.len())
        .map(|i| story.text(i, true))
        .collect();
    let all = all.join("\n");
    for secret in [
        "poisoned", "Poisoned", "killed", "Scarlet", "told", "master",
    ] {
        assert!(!all.contains(secret), "{secret} in:\n{all}");
    }
    assert!(all.contains("Elena nominated Theo"));
    // What going back changes gives nothing away either.
    for i in 0..story.things.len() - 1 {
        let change = story.going_back(i, true).unwrap();
        let says = change.say + &change.detail;
        assert!(
            !says.contains("Scarlet") && !says.contains("oison"),
            "{says}"
        );
    }
}

#[test]
fn going_back_lands_where_the_next_thing_was_about_to_happen() {
    let table = played("landing");
    let story = table.story();
    let find = |text: &str| {
        let mut all = 0..story.things.len();
        all.find(|i| story.text(*i, false).starts_with(text))
            .unwrap()
    };

    // Back to before the Imp killed: at their step, with Nora alive.
    let change = story.going_back(find("Night 2 began"), false).unwrap();
    assert_eq!(change.say, "Back to the start of night 2");
    assert_eq!(
        change.detail,
        "8 alive. Nora is alive again. Sam gets their dead vote back. \
         Players still know what they were shown."
    );
    assert_eq!(change.count, 7);
    let to = story.version_after(find("Night 2 began"));
    table.post("/game/rewind", json!({ "to_version": to }));
    let game = table.game();
    assert_eq!(game.current_night_step, "Imp");
    assert!(game.players.iter().all(|p| p.is_alive || p.name == "Sam"));

    // And the story is the same up to there.
    let again = table.story();
    assert_eq!(
        told(&again).last(),
        Some(&("Night 2".into(), vec!["Night 2 began.".into()]))
    );
    assert_eq!(again.version_after(again.things.len() - 1), again.version);
}

#[test]
fn a_change_says_what_the_block_and_the_dead_vote_do() {
    let table = played("votes");
    vote(
        &table,
        "Maya",
        "Jonah",
        &["Maya", "Priya", "Jonah", "Elena", "Nora"],
    );
    let story = table.story();
    let last = story.things.len() - 1;
    let change = story.going_back(last - 1, true).unwrap();
    assert_eq!(change.say, "Back to day 2, after Priya nominated Ben");
    assert_eq!(
        change.detail,
        "7 alive. Ben is on the block with 4 votes. Nora gets their dead vote back."
    );
    let change = story.going_back(last - 2, true).unwrap();
    assert_eq!(
        change.detail,
        "7 alive. Nora gets their dead vote back. Nobody is on the block."
    );
    // An unannounced death is still secret.
    let change = story.going_back(9, true).unwrap();
    assert_eq!(change.say, "Back to night 2");
    assert!(change.detail.starts_with("8 alive. Nora is alive again."));
}

#[test]
fn one_change_of_mind_is_one_thing() {
    let table = Table::new("minds", "trouble_brewing", &TOWN, true);
    step(&table, "Poisoner");
    table.mark("Maya", "Poisoned", "Theo");
    let off = json!({ "name": "Maya", "status_effect": "Poisoned", "source": "Theo" });
    table.post("/players/remove_status_effect", off);
    table.mark("Sam", "Poisoned", "Theo");
    for bluffs in [
        vec!["Slayer"],
        vec!["Slayer", "Mayor"],
        vec!["Slayer", "Mayor", "Saint"],
    ] {
        table.post("/game/bluffs", json!({ "bluffs": bluffs }));
    }
    let story = table.story();
    let things: Vec<String> = told(&story).remove(0).1;
    assert_eq!(
        things[2..],
        [
            "Theo poisoned Sam.",
            "The bluffs were set to Slayer, Mayor and Saint."
        ]
    );
    // Without the change of mind, Maya is the one who is poisoned.
    table.post(
        "/game/rewind",
        json!({ "to_version": story.version_after(1) }),
    );
    let game = table.game();
    let maya = game.players.iter().find(|p| p.name == "Maya").unwrap();
    assert_eq!(maya.status_effects, ["Poisoned"]);
}

#[test]
fn a_day_opened_too_early_leaves_no_trace() {
    let table = Table::new("early", "trouble_brewing", &TOWN, true);
    step(&table, "Poisoner");
    table.mark("Maya", "Poisoned", "Theo");
    step(&table, "Dawn");
    step(&table, "Empath");
    shown(&table, "Empath", "Maya", "1");
    let story = table.story();
    let told = told(&story);
    assert_eq!(told.len(), 1, "{told:?}");
    assert_eq!(told[0].1.len(), 3);
}

#[test]
fn a_player_has_their_own_part_of_it() {
    let table = played("theirs");
    let story = table.story();
    let id = |name: &str| {
        table
            .game()
            .players
            .iter()
            .find(|p| p.name == name)
            .unwrap()
            .id
    };
    let of = |name: &str| -> Vec<(String, String, Option<&str>)> {
        let theirs = story.of(id(name)).into_iter();
        theirs
            .map(|(night, thing)| (night, thing.without(name), thing.note))
            .collect()
    };
    let night = |n: &str, what: &str, note| (n.to_string(), what.to_string(), note);
    assert_eq!(
        of("Maya"),
        [night("Night 1", "Told 1", Some("They were poisoned."))]
    );
    assert_eq!(
        of("Elena"),
        [night("Night 1", "Chose Maya and Ben, told no", None)]
    );
    assert_eq!(of("Theo"), [night("Night 1", "Poisoned Maya", None)]);
    assert_eq!(of("Jonah"), [night("Night 2", "Killed Nora", None)]);
    assert!(of("Sam").is_empty());
}
