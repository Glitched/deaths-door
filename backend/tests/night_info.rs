//! What the storyteller is told to show at each night step.

mod common;

use common::*;
use serde_json::{json, Value};

async fn game(app: &axum::Router, script: &str, players: &[(&str, &str)]) {
    post_ok(app, "/game/new", json!({ "script_name": script })).await;
    for (player, role) in players {
        add_player_with_role(app, player, role).await;
    }
}

async fn mark(app: &axum::Router, name: &str, effect: &str) {
    post_ok(
        app,
        "/players/add_status_effect",
        json!({ "name": name, "status_effect": effect }),
    )
    .await;
}

async fn kill(app: &axum::Router, name: &str) {
    post_ok(
        app,
        "/players/set_alive",
        json!({ "name": name, "is_alive": false }),
    )
    .await;
}

async fn step(app: &axum::Router, name: &str) -> Value {
    let state = get_ok(app, "/game/state").await;
    let steps = state["night_steps"].as_array().unwrap();
    steps
        .iter()
        .find(|s| s["name"] == name)
        .unwrap_or_else(|| panic!("no {name} step in {steps:?}"))
        .clone()
}

/// The only card of a step.
async fn card(app: &axum::Router, name: &str) -> Value {
    let step = step(app, name).await;
    let cards = step["cards"].as_array().unwrap();
    assert_eq!(cards.len(), 1, "{step}");
    cards[0].clone()
}

async fn day(app: &axum::Router) {
    post_ok(app, "/game/day/begin", json!({})).await;
}

async fn night(app: &axum::Router) {
    post_ok(app, "/game/night/begin", json!({})).await;
}

async fn execute(app: &axum::Router, name: &str) {
    post_ok(
        app,
        "/game/chopping_block",
        json!({ "player_name": name, "votes": 9 }),
    )
    .await;
    post_ok(app, "/game/day/end", json!({})).await;
}

#[tokio::test]
async fn a_healthy_empath_gets_one_true_answer() {
    let app = test_app();
    let players = [("Erin", "Empath"), ("Ivy", "Imp"), ("Mo", "Monk")];
    game(&app, "trouble_brewing", &players).await;

    let card = card(&app, "Empath").await;
    assert_eq!(card["show_to"], json!(["Erin"]));
    assert_eq!(
        card["truth"],
        json!({ "type": "number", "value": 1, "can_show": [1] })
    );
    assert_eq!(card["honesty"], "must_be_true");
    assert_eq!(card["reasons"], json!([]));
    assert_eq!(step(&app, "Empath").await["wake"], json!(["Erin"]));
}

#[tokio::test]
async fn a_poisoned_or_drunk_empath_may_be_lied_to_and_the_truth_is_given() {
    let app = test_app();
    let players = [
        ("Erin", "Empath"),
        ("Pam", "Poisoner"),
        ("Mo", "Monk"),
        ("Sam", "Soldier"),
    ];
    game(&app, "trouble_brewing", &players).await;
    mark(&app, "Erin", "Poisoned").await;

    let shown = card(&app, "Empath").await;
    assert_eq!(shown["honesty"], "may_be_false");
    assert_eq!(shown["reasons"], json!(["Erin is poisoned (from Pam)"]));
    assert_eq!(
        shown["truth"],
        json!({ "type": "number", "value": 1, "can_show": [0, 1, 2] })
    );

    post_ok(
        &app,
        "/players/remove_status_effect",
        json!({ "name": "Erin", "status_effect": "Poisoned" }),
    )
    .await;
    mark(&app, "Erin", "Is the Drunk").await;
    let shown = card(&app, "Empath").await;
    assert_eq!(shown["honesty"], "may_be_false");
    assert_eq!(shown["reasons"], json!(["Erin is the Drunk"]));

    let state = get_ok(&app, "/game/state").await;
    let erin = find_player(&state["players"], "Erin");
    assert_eq!(erin["character"]["name"], "Empath");
    assert_eq!(erin["true_character"], "Drunk");
    assert_eq!(erin["impairments"], json!(["Erin is the Drunk"]));
}

#[tokio::test]
async fn the_recluse_and_spy_widen_the_answers_only_when_they_matter() {
    let app = test_app();
    let players = [
        ("Erin", "Empath"),
        ("Rex", "Recluse"),
        ("Mo", "Monk"),
        ("Cho", "Chef"),
        ("Ivy", "Imp"),
        ("Spy", "Spy"),
    ];
    game(&app, "trouble_brewing", &players).await;

    // Neighbors: Spy (evil, may count as good) and Rex (good, may count as evil).
    let empath = card(&app, "Empath").await;
    assert_eq!(
        empath["truth"],
        json!({ "type": "number", "value": 1, "can_show": [0, 1, 2] })
    );
    assert_eq!(empath["honesty"], "may_be_false");
    assert_eq!(empath["reasons"].as_array().unwrap().len(), 2);

    // Rex sits between good players, so only the Spy changes the pair with Ivy.
    let chef = card(&app, "Chef").await;
    assert_eq!(
        chef["truth"],
        json!({ "type": "number", "value": 1, "can_show": [0, 1] })
    );
    assert_eq!(chef["reasons"], json!(["Spy (the Spy) may count as good"]));

    // A poisoned Spy registers truthfully.
    mark(&app, "Spy", "Poisoned").await;
    assert_eq!(card(&app, "Chef").await["honesty"], "must_be_true");
}

#[tokio::test]
async fn dead_neighbors_are_skipped_and_travelers_need_an_alignment() {
    let app = test_app();
    let players = [
        ("Erin", "Empath"),
        ("Mo", "Monk"),
        ("Ivy", "Imp"),
        ("Sam", "Soldier"),
    ];
    game(&app, "trouble_brewing", &players).await;
    assert_eq!(card(&app, "Empath").await["truth"]["value"], 0);
    kill(&app, "Mo").await;
    assert_eq!(card(&app, "Empath").await["truth"]["value"], 1);

    post_ok(
        &app,
        "/players/add_traveler",
        json!({ "name": "Tom", "traveler": "Thief" }),
    )
    .await;
    let empath = step(&app, "Empath").await;
    assert_eq!(empath["missing"], "Set the alignment of Tom");
    post_ok(
        &app,
        "/players/set_alignment",
        json!({ "name": "Tom", "alignment": "evil" }),
    )
    .await;
    let empath = step(&app, "Empath").await;
    assert_eq!(empath["missing"], Value::Null);
    assert_eq!(empath["cards"][0]["truth"]["value"], 2);
}

#[tokio::test]
async fn first_night_townsfolk_read_the_marked_players() {
    let app = test_app();
    let players = [
        ("Wes", "Washerwoman"),
        ("Lib", "Librarian"),
        ("Inv", "Investigator"),
        ("Cho", "Chef"),
        ("Spy", "Spy"),
    ];
    game(&app, "trouble_brewing", &players).await;

    let washerwoman = step(&app, "Washerwoman").await;
    assert_eq!(washerwoman["cards"], json!([]));
    assert_eq!(
        washerwoman["missing"],
        "Mark \"Washerwoman's Townsfolk\" and \"Washerwoman's Wrong\""
    );
    mark(&app, "Cho", "Washerwoman's Townsfolk").await;
    mark(&app, "Lib", "Washerwoman's Wrong").await;
    let shown = card(&app, "Washerwoman").await;
    assert_eq!(shown["truth"]["character"]["name"], "Chef");
    // In seating order, so the order doesn't give the answer away.
    assert_eq!(shown["truth"]["players"], json!(["Lib", "Cho"]));
    assert_eq!(shown["honesty"], "must_be_true");

    // Nobody is an Outsider, but the Spy could pass for one.
    let librarian = card(&app, "Librarian").await;
    assert_eq!(
        librarian["truth"],
        json!({ "type": "none_in_play", "category": "outsider" })
    );
    assert_eq!(librarian["honesty"], "may_be_false");

    // The Drunk is an Outsider, whatever they believe.
    mark(&app, "Cho", "Is the Drunk").await;
    mark(&app, "Cho", "Librarian's Outsider").await;
    mark(&app, "Wes", "Librarian's Wrong").await;
    let librarian = card(&app, "Librarian").await;
    assert_eq!(librarian["truth"]["character"]["name"], "Drunk");
    assert_eq!(
        step(&app, "Washerwoman").await["missing"],
        "Move \"Washerwoman's Townsfolk\": Cho is the Drunk, the wrong type of character"
    );

    // The Spy marked as a Townsfolk: the storyteller picks which.
    post_ok(
        &app,
        "/players/remove_status_effect",
        json!({ "name": "Cho", "status_effect": "Washerwoman's Townsfolk" }),
    )
    .await;
    mark(&app, "Spy", "Washerwoman's Townsfolk").await;
    let shown = card(&app, "Washerwoman").await;
    assert_eq!(shown["truth"]["character"], Value::Null);
    assert_eq!(
        shown["reasons"],
        json!(["Spy (the Spy) may show as a Townsfolk or Outsider"])
    );
}

#[tokio::test]
async fn evil_team_info_needs_seven_players_and_three_bluffs() {
    let app = test_app();
    let mut players = vec![
        ("Lu", "Pukka"),
        ("Zed", "Zombuul"),
        ("Min", "Assassin"),
        ("Fay", "Fool"),
        ("Sal", "Sailor"),
        ("Tia", "Tinker"),
    ];
    game(&app, "bad_moon_rising", &players).await;
    mark(&app, "Lu", "Is the Lunatic").await;
    let info = step(&app, "Minion Info").await;
    assert!(info["skip"].as_str().unwrap().contains("fewer than 7"));
    assert_eq!(info["wake"], json!([]));

    players.push(("Cy", "Courtier"));
    add_player_with_role(&app, "Cy", "Courtier").await;
    let info = step(&app, "Minion Info").await;
    assert_eq!(info["skip"], Value::Null);
    assert_eq!(info["wake"], json!(["Min"]));
    assert_eq!(info["cards"][0]["truth"]["demons"], json!(["Zed"]));

    let info = step(&app, "Demon Info").await;
    assert_eq!(info["wake"], json!(["Zed"]));
    assert_eq!(info["missing"], "Choose 3 bluffs");
    post_ok(
        &app,
        "/game/bluffs",
        json!({ "bluffs": ["Gossip", "Fool", "Gambler"] }),
    )
    .await;
    assert_eq!(
        step(&app, "Demon Info").await["missing"],
        "Choose other bluffs: Fool in play"
    );
    post_ok(
        &app,
        "/game/bluffs",
        json!({ "bluffs": ["Gossip", "Gambler", "Goon"] }),
    )
    .await;
    let info = step(&app, "Demon Info").await;
    assert_eq!(info["missing"], Value::Null);
    let truth = &info["cards"][0]["truth"];
    assert_eq!(truth["minions"], json!(["Min"]));
    assert_eq!(truth["lunatics"], json!(["Lu"]));
    assert_eq!(truth["bluffs"].as_array().unwrap().len(), 3);
}

#[tokio::test]
async fn the_fortune_teller_step_lists_every_yes() {
    let app = test_app();
    let players = [
        ("Fae", "Fortune Teller"),
        ("Ivy", "Imp"),
        ("Rex", "Recluse"),
        ("Cho", "Chef"),
    ];
    game(&app, "trouble_brewing", &players).await;
    let teller = step(&app, "Fortune Teller").await;
    assert_eq!(
        teller["missing"],
        "Mark the \"Fortune Teller's Red Herring\""
    );
    assert_eq!(teller["choose"], 2);

    mark(&app, "Cho", "Fortune Teller's Red Herring").await;
    let truth = card(&app, "Fortune Teller").await["truth"].clone();
    let who = |key: &str| -> Vec<String> {
        let picks = truth[key].as_array().unwrap();
        let names = picks.iter().map(|p| p["player"].as_str().unwrap().into());
        names.collect()
    };
    assert_eq!(who("yes"), ["Ivy", "Cho"]);
    assert_eq!(who("maybe"), ["Rex"]);
}

#[tokio::test]
async fn the_undertaker_and_ravenkeeper_learn_true_characters() {
    let app = test_app();
    let players = [
        ("Una", "Undertaker"),
        ("Rae", "Ravenkeeper"),
        ("Cho", "Chef"),
        ("Ivy", "Imp"),
        ("Mo", "Monk"),
        ("Rex", "Recluse"),
    ];
    game(&app, "trouble_brewing", &players).await;
    mark(&app, "Cho", "Is the Drunk").await;
    day(&app).await;
    execute(&app, "Cho").await;
    night(&app).await;

    let shown = card(&app, "Undertaker").await;
    let entry = &shown["truth"]["entries"][0];
    assert_eq!(entry["player"], "Cho");
    assert_eq!(entry["character"]["name"], "Drunk");

    let raven = step(&app, "Ravenkeeper").await;
    assert_eq!(raven["skip"], "Rae didn't die tonight");
    assert_eq!(raven["wake"], json!([]));
    kill(&app, "Rae").await;
    let raven = step(&app, "Ravenkeeper").await;
    assert_eq!(raven["skip"], Value::Null);
    assert_eq!(raven["wake"], json!(["Rae"]));
    assert_eq!(raven["reminders"], json!(["Ravenkeeper's Target"]));
    mark(&app, "Rex", "Ravenkeeper's Target").await;
    let shown = card(&app, "Ravenkeeper").await;
    assert_eq!(
        shown["reasons"],
        json!(["Rex (the Recluse) may show as a Minion or Demon"])
    );

    // The next day a dead player is executed, which isn't a death.
    day(&app).await;
    execute(&app, "Rae").await;
    night(&app).await;
    assert_eq!(
        step(&app, "Undertaker").await["skip"],
        "Nobody died by execution today"
    );
}

#[tokio::test]
async fn an_executed_ravenkeeper_does_not_wake() {
    let app = test_app();
    let players = [("Rae", "Ravenkeeper"), ("Ivy", "Imp"), ("Mo", "Monk")];
    game(&app, "trouble_brewing", &players).await;
    day(&app).await;
    execute(&app, "Rae").await;
    night(&app).await;
    assert_eq!(
        step(&app, "Ravenkeeper").await["skip"],
        "Rae didn't die tonight"
    );
}

#[tokio::test]
async fn new_demons_are_told_once() {
    let app = test_app();
    let players = [
        ("Ivy", "Imp"),
        ("Sue", "Scarlet Woman"),
        ("Pam", "Poisoner"),
        ("Mo", "Monk"),
    ];
    game(&app, "trouble_brewing", &players).await;
    day(&app).await;
    night(&app).await;
    assert_eq!(
        step(&app, "Scarlet Woman").await["skip"],
        "The Scarlet Woman hasn't become the Demon"
    );
    day(&app).await;
    execute(&app, "Ivy").await;
    post_ok(
        &app,
        "/players/set_character",
        json!({ "name": "Sue", "character": "Imp" }),
    )
    .await;
    night(&app).await;
    let woman = step(&app, "Scarlet Woman").await;
    assert_eq!(woman["wake"], json!(["Sue"]));
    let truth = &woman["cards"][0]["truth"];
    assert_eq!(truth["character"]["name"], "Imp");
    assert_eq!(truth["alignment"], "evil");
    assert_eq!(step(&app, "Imp").await["cards"], json!([]));

    // Sue kills themself and Pam inherits, which the Imp's own step covers.
    kill(&app, "Sue").await;
    post_ok(
        &app,
        "/players/set_character",
        json!({ "name": "Pam", "character": "Imp" }),
    )
    .await;
    let imp = step(&app, "Imp").await;
    assert_eq!(imp["wake"], json!(["Pam"]));
    assert_eq!(imp["cards"][0]["show_to"], json!(["Pam"]));
}

const SECTS: [(&str, &str); 8] = [
    ("Fio", "Flowergirl"),
    ("Tom", "Town Crier"),
    ("Ori", "Oracle"),
    ("Wit", "Witch"),
    ("Clo", "Clockmaker"),
    ("Sea", "Seamstress"),
    ("Fang", "Fang Gu"),
    ("Bar", "Barber"),
];

#[tokio::test]
async fn the_day_is_remembered_for_the_flowergirl_town_crier_and_oracle() {
    let app = test_app();
    game(&app, "sects_and_violets", &SECTS).await;
    // Wit is 3 seats from Fang.
    assert_eq!(card(&app, "Clockmaker").await["truth"]["value"], 3);
    day(&app).await;
    post_ok(
        &app,
        "/game/nominations",
        json!({ "player_name": "Bar", "nominator": "Wit",
                "voters": ["Fang", "Wit", "Clo", "Sea"] }),
    )
    .await;
    // Fang stops being the Demon before the Flowergirl acts, but voted as one.
    post_ok(&app, "/game/day/end", json!({})).await;
    night(&app).await;
    kill(&app, "Fang").await;
    post_ok(
        &app,
        "/players/set_character",
        json!({ "name": "Fang", "character": "Klutz" }),
    )
    .await;

    let yes = json!({ "type": "yes_no", "value": true });
    assert_eq!(card(&app, "Flowergirl").await["truth"], yes);
    assert_eq!(card(&app, "Town Crier").await["truth"], yes);
    // Bar is good; Fang is evil.
    assert_eq!(card(&app, "Oracle").await["truth"]["value"], 1);
    assert_eq!(step(&app, "Barber").await["skip"], Value::Null);

    // A quiet day resets all of it.
    day(&app).await;
    post_ok(
        &app,
        "/game/nominations",
        json!({ "player_name": "Tom", "voters": ["Fio"] }),
    )
    .await;
    night(&app).await;
    assert_eq!(card(&app, "Flowergirl").await["truth"]["value"], false);
    let crier = step(&app, "Town Crier").await;
    assert_eq!(crier["cards"][0]["truth"]["value"], false);
    assert_eq!(
        crier["missing"],
        "Check who nominated Tom: it wasn't recorded"
    );
}

#[tokio::test]
async fn a_vortox_makes_townsfolk_information_false() {
    let app = test_app();
    let players = [
        ("Clo", "Clockmaker"),
        ("Vic", "Vortox"),
        ("Wit", "Witch"),
        ("Sea", "Seamstress"),
        ("Ori", "Oracle"),
    ];
    game(&app, "sects_and_violets", &players).await;
    let clock = card(&app, "Clockmaker").await;
    assert_eq!(clock["honesty"], "must_be_false");
    assert_eq!(clock["reasons"], json!(["a Vortox is in play"]));
    assert_eq!(
        clock["truth"],
        json!({ "type": "number", "value": 1, "can_show": [2] })
    );
    // Even a poisoned Townsfolk gets false information.
    mark(&app, "Clo", "Poisoned").await;
    assert_eq!(card(&app, "Clockmaker").await["honesty"], "must_be_false");

    // A poisoned Vortox has no such effect, and the Barista overrides both.
    mark(&app, "Vic", "Poisoned").await;
    assert_eq!(card(&app, "Clockmaker").await["honesty"], "may_be_false");
    mark(&app, "Clo", "Sober & Healthy").await;
    assert_eq!(card(&app, "Clockmaker").await["honesty"], "must_be_true");

    mark(&app, "Sea", "No Ability").await;
    assert_eq!(
        step(&app, "Seamstress").await["skip"],
        "No ability left: Sea"
    );
}

#[tokio::test]
async fn bad_moon_rising_steps() {
    let app = test_app();
    let players = [
        ("Gran", "Grandmother"),
        ("Kid", "Sailor"),
        ("God", "Godfather"),
        ("Tin", "Tinker"),
        ("Moo", "Moonchild"),
        ("Zed", "Zombuul"),
        ("Mia", "Minstrel"),
    ];
    game(&app, "bad_moon_rising", &players).await;
    assert_eq!(
        step(&app, "Grandmother").await["missing"],
        "Mark a good player with \"Grandchild\""
    );
    mark(&app, "Kid", "Grandchild").await;
    let gran = card(&app, "Grandmother").await;
    assert_eq!(gran["truth"]["entries"][0]["character"]["name"], "Sailor");
    let outsiders = card(&app, "Godfather").await["truth"]["characters"].clone();
    assert_eq!(outsiders.as_array().unwrap().len(), 2);

    // Everyone but the Minstrel is drunk after a Minion's execution.
    mark(&app, "Mia", "Everyone Is Drunk").await;
    assert_eq!(card(&app, "Grandmother").await["honesty"], "may_be_false");
    let state = get_ok(&app, "/game/state").await;
    assert_eq!(
        find_player(&state["players"], "Mia")["impairments"],
        json!([])
    );

    // Moo dies tonight, learns it by day, and acts the night after.
    day(&app).await;
    night(&app).await;
    assert_eq!(
        step(&app, "Godfather").await["skip"],
        "No Outsider died today"
    );
    assert_eq!(step(&app, "Zombuul").await["skip"], Value::Null);
    kill(&app, "Moo").await;
    assert_eq!(
        step(&app, "Moonchild").await["skip"],
        "Moo didn't die before tonight"
    );
    day(&app).await;
    execute(&app, "Tin").await;
    night(&app).await;
    assert_eq!(step(&app, "Moonchild").await["skip"], Value::Null);
    assert_eq!(step(&app, "Godfather").await["skip"], Value::Null);
    assert_eq!(
        step(&app, "Zombuul").await["skip"],
        "Someone died today: Tin"
    );
    assert_eq!(
        step(&app, "Grandmother").await["skip"],
        "The grandchild didn't die tonight"
    );
}

/// Recording what was shown is optional: cards are the same with or without it.
#[tokio::test]
async fn what_was_shown_comes_back_on_later_cards() {
    let app = test_app();
    let players = [("Erin", "Empath"), ("Ivy", "Imp"), ("Mo", "Monk")];
    game(&app, "trouble_brewing", &players).await;
    let before = card(&app, "Empath").await;
    assert_eq!(before["previously_shown"], json!([]));
    post_ok(
        &app,
        "/game/night/shown",
        json!({ "step": "Empath", "players": ["Erin"], "shown": "2" }),
    )
    .await;
    day(&app).await;
    night(&app).await;
    post_ok(
        &app,
        "/players/rename",
        json!({ "name": "Erin", "new_name": "Eri" }),
    )
    .await;
    let after = card(&app, "Empath").await;
    assert_eq!(
        after["previously_shown"],
        json!([{ "night": 1, "shown": "2" }])
    );
    assert_eq!(after["truth"], before["truth"]);
    let (_, journal) = get_text(&app, "/game/journal").await;
    assert!(journal.contains("- Erin saw 2 (Empath)"), "{journal}");

    for bad in [
        json!({ "step": "Empath", "players": [], "shown": "2" }),
        json!({ "step": "Empath", "players": ["Nobody"], "shown": "2" }),
        json!({ "step": "Lunch", "players": ["Eri"], "shown": "2" }),
    ] {
        assert!(post(&app, "/game/night/shown", bad)
            .await
            .0
            .is_client_error());
    }
}

/// Every step of every script works out without a panic, whoever holds it.
#[tokio::test]
async fn every_step_of_every_script_is_planned() {
    for script in ["trouble_brewing", "sects_and_violets", "bad_moon_rising"] {
        let app = test_app();
        post_ok(&app, "/game/new", json!({ "script_name": script })).await;
        let roles = get_ok(&app, "/game/script/roles").await;
        for role in roles.as_array().unwrap() {
            let role = role["name"].as_str().unwrap();
            if !["Drunk", "Lunatic"].contains(&role) {
                add_player_with_role(&app, &format!("P-{role}"), role).await;
            }
        }
        for uri in ["/game/script/night/first", "/game/script/night/other"] {
            for step in get_ok(&app, uri).await.as_array().unwrap() {
                let told = step["skip"].is_null() || step["cards"] == json!([]);
                assert!(told, "a skipped step has nothing to show: {step}");
            }
        }
    }
}

async fn mark_from(app: &axum::Router, name: &str, effect: &str, source: &str) {
    let body = json!({ "name": name, "status_effect": effect, "source": source });
    post_ok(app, "/players/add_status_effect", body).await;
}

async fn impairments(app: &axum::Router, name: &str) -> usize {
    let state = get_ok(app, "/game/state").await;
    let player = find_player(&state["players"], name);
    player["impairments"].as_array().unwrap().len()
}

const MOON: [(&str, &str); 6] = [
    ("Zoe", "Pukka"),
    ("Exa", "Exorcist"),
    ("Dev", "Devil's Advocate"),
    ("Gil", "Gambler"),
    ("Sal", "Sailor"),
    ("Cor", "Courtier"),
];

#[tokio::test]
async fn an_exorcised_demon_does_not_wake() {
    let app = test_app();
    game(&app, "bad_moon_rising", &MOON).await;
    post_ok(&app, "/game/day/begin", json!({})).await;
    post_ok(&app, "/game/night/begin", json!({})).await;
    let pukka = |state: Value| {
        let steps = state["night_steps"].as_array().unwrap().clone();
        steps.into_iter().find(|s| s["name"] == "Pukka").unwrap()
    };
    mark_from(&app, "Zoe", "Chosen", "Exa").await;
    let step = pukka(get_ok(&app, "/game/state").await);
    assert_eq!(step["skip"], "The Exorcist chose Zoe");

    // Whoever is poisoned from the night before still dies.
    mark_from(&app, "Gil", "Poisoned", "Zoe").await;
    let step = pukka(get_ok(&app, "/game/state").await);
    assert_eq!((&step["skip"], &step["wake"]), (&json!(null), &json!([])));

    // A drunk Exorcist stops nobody.
    mark_from(&app, "Exa", "Drunk", "Sal").await;
    let step = pukka(get_ok(&app, "/game/state").await);
    assert_eq!(step["wake"], json!(["Zoe"]));

    // The choice is only for tonight, but known the night after.
    let day = post_ok(&app, "/game/day/begin", json!({})).await;
    let effects = &find_player(&day["players"], "Zoe")["status_effects"];
    assert_eq!(effects, &json!(["Chosen Last Night"]));
    post_ok(&app, "/game/night/begin", json!({})).await;
    let day = post_ok(&app, "/game/day/begin", json!({})).await;
    let effects = &find_player(&day["players"], "Zoe")["status_effects"];
    assert_eq!(effects, &json!([]));
}

#[tokio::test]
async fn a_reminder_from_somebody_drunk_does_nothing() {
    let app = test_app();
    game(&app, "bad_moon_rising", &MOON).await;
    mark_from(&app, "Gil", "Poisoned", "Zoe").await;
    assert_eq!(impairments(&app, "Gil").await, 1);
    mark_from(&app, "Zoe", "Drunk 1", "Cor").await;
    assert_eq!(impairments(&app, "Gil").await, 0);
    // Two who impair each other both count.
    mark_from(&app, "Cor", "Poisoned", "Zoe").await;
    assert_eq!(impairments(&app, "Zoe").await, 1);
    assert_eq!(impairments(&app, "Cor").await, 1);
}

#[tokio::test]
async fn a_kept_ability_keeps_its_reminders() {
    let app = test_app();
    let town = [
        ("Vig", "Vigormortis"),
        ("Wes", "Witch"),
        ("Phil", "Philosopher"),
        ("Clo", "Clockmaker"),
        ("Oz", "Oracle"),
    ];
    game(&app, "sects_and_violets", &town).await;
    post_ok(&app, "/game/day/begin", json!({})).await;
    post_ok(&app, "/game/night/begin", json!({})).await;
    mark_from(&app, "Oz", "Cursed", "Wes").await;
    mark_from(&app, "Wes", "Has Ability", "Vig").await;
    let kill = |name: &str| json!({ "name": name, "is_alive": false });
    post_ok(&app, "/players/set_alive", kill("Wes")).await;
    let state = get_ok(&app, "/game/state").await;
    let effects = &find_player(&state["players"], "Oz")["status_effects"];
    assert_eq!(effects, &json!(["Cursed"]));

    // The Philosopher's drunk is theirs, whoever they become.
    let become_ = json!({ "name": "Phil", "character": "Clockmaker" });
    post_ok(&app, "/players/set_character", become_).await;
    mark_from(&app, "Phil", "Is the Philosopher", "Phil").await;
    mark_from(&app, "Clo", "Drunk", "Phil").await;
    assert_eq!(impairments(&app, "Clo").await, 1);
    post_ok(&app, "/players/set_alive", kill("Phil")).await;
    assert_eq!(impairments(&app, "Clo").await, 0);
}
