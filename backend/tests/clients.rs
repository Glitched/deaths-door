//! What clients rely on to stay in step: revisions, safe retries, refusing
//! outdated changes, undo and redo, the saved-game list, and error codes.

mod common;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use axum::Router;
use common::*;
use http_body_util::BodyExt;
use serde_json::{json, Value};
use tower::ServiceExt;

async fn send(
    app: &Router,
    method: &str,
    uri: &str,
    headers: &[(&str, &str)],
    body: Value,
) -> (StatusCode, Value) {
    let mut request = Request::builder()
        .method(method)
        .uri(uri)
        .header("content-type", "application/json");
    for (name, value) in headers {
        request = request.header(*name, *value);
    }
    let response = app
        .clone()
        .oneshot(request.body(Body::from(body.to_string())).unwrap())
        .await
        .unwrap();
    let status = response.status();
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}

async fn state(app: &Router) -> Value {
    get_ok(app, "/game/state").await
}

fn text(value: &Value) -> String {
    value.as_str().unwrap().to_string()
}

async fn day_with_four(app: &Router) {
    let players = [
        ("Ann", "Imp"),
        ("Bob", "Chef"),
        ("Cat", "Monk"),
        ("Dan", "Butler"),
    ];
    game_with_players(app, &players).await;
    post_ok(app, "/game/day/begin", json!({})).await;
}

#[tokio::test]
async fn the_revision_rises_with_every_visible_change() {
    let app = test_app();
    day_with_four(&app).await;
    let mut last = state(&app).await["revision"].as_u64().unwrap();
    // JavaScript can hold it exactly.
    assert!(last < 1 << 53);
    let start = json!({ "player_name": "Bob" });
    let voter = json!({ "player_name": "Ann", "voting": true });
    for (uri, body) in [
        ("/game/vote/start", start),
        ("/game/vote/voter", voter),
        ("/timer/add/30", json!({})),
        ("/game/undo", json!({})),
        ("/game/redo", json!({})),
        ("/lights/scene/drama?silent=true", json!({})),
        ("/game/new", json!({ "script_name": "trouble_brewing" })),
    ] {
        post_ok(&app, uri, body).await;
        let revision = state(&app).await["revision"].as_u64().unwrap();
        assert!(revision > last, "{uri} didn't raise the revision");
        last = revision;
    }
}

#[tokio::test]
async fn a_retry_with_the_same_key_happens_once() {
    let app = test_app();
    new_game(&app).await;
    let add = json!({ "names": ["Chef"] });
    let key = [("idempotency-key", "abc")];
    let first = send(&app, "POST", "/characters/add/multi", &key, add.clone()).await;
    let retry = send(&app, "POST", "/characters/add/multi", &key, add.clone()).await;
    assert_eq!(first, retry);
    assert_eq!(first.0, StatusCode::OK);
    assert_eq!(
        state(&app).await["included_roles"]
            .as_array()
            .unwrap()
            .len(),
        1
    );

    let (status, body) = send(
        &app,
        "POST",
        "/characters/add/multi",
        &key,
        json!({ "names": ["Imp"] }),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body["code"], "request_id_reused");

    // A failure changed nothing, so its key can be tried again.
    let key = [("idempotency-key", "def")];
    let begin = |uri| send(&app, "POST", uri, &key, json!({}));
    assert_eq!(begin("/game/night/begin").await.1["code"], "wrong_phase");
    post_ok(&app, "/game/day/begin", json!({})).await;
    assert_eq!(begin("/game/night/begin").await.0, StatusCode::OK);
}

/// Retries sent before the first attempt finishes still only count once.
#[tokio::test]
async fn simultaneous_retries_happen_once() {
    let app = test_app();
    new_game(&app).await;
    let key = [("idempotency-key", "same")];
    let add = || send(&app, "POST", "/timer/add/60", &key, json!({}));
    let (a, b, c) = tokio::join!(add(), add(), add());
    assert_eq!(a, b);
    assert_eq!(b, c);
    assert_eq!(state(&app).await["timer"]["seconds"], 360);
}

#[tokio::test]
async fn an_outdated_change_is_refused() {
    let app = test_app();
    day_with_four(&app).await;
    let old = text(&state(&app).await["state_tag"]);
    let rewind = json!({ "to_version": 1 });
    let send_with = |tag: String| {
        let (app, body) = (&app, rewind.clone());
        async move { send(app, "POST", "/game/rewind", &[("if-match", &tag)], body).await }
    };

    // The timer and votes don't make a screen outdated.
    post_ok(&app, "/timer/add/5", json!({})).await;
    assert_eq!(state(&app).await["state_tag"], old.as_str());

    // Another device records something, then takes it back and does something
    // else, so the version number is the same but the game isn't.
    post_ok(&app, "/game/day/end", json!({})).await;
    let other = text(&state(&app).await["state_tag"]);
    let version = state(&app).await["version"].clone();
    post_ok(&app, "/game/undo", json!({})).await;
    post_ok(&app, "/game/night/begin", json!({})).await;
    assert_eq!(state(&app).await["version"], version);
    for tag in [&old, &other] {
        let (status, body) = send_with(tag.clone()).await;
        assert_eq!(status, StatusCode::PRECONDITION_FAILED);
        assert_eq!(body["code"], "stale_state");
    }
    assert_eq!(state(&app).await["version"], version);

    let current = text(&state(&app).await["state_tag"]);
    let quoted = format!("\"{current}\"");
    assert_eq!(send_with(quoted).await.0, StatusCode::OK);
}

#[tokio::test]
async fn undo_and_redo_walk_back_and_forth() {
    let app = test_app();
    day_with_four(&app).await;
    post_ok(&app, "/game/day/end", json!({})).await;
    let end = state(&app).await;
    assert_eq!(end["can_redo"], false);
    assert_eq!(
        post(&app, "/game/redo", json!({})).await.1["code"],
        "nothing_to_redo"
    );

    post_ok(&app, "/game/undo", json!({})).await;
    let back = post_ok(&app, "/game/undo", json!({})).await;
    assert_eq!(back["phase"], "night");
    assert_eq!(back["can_redo"], true);
    let forward = post_ok(&app, "/game/redo", json!({})).await;
    assert_eq!(forward["phase"], "day");
    assert_eq!(forward["nominations_closed"], false);
    let forward = post_ok(&app, "/game/redo", json!({})).await;
    assert_eq!(forward["state_tag"], end["state_tag"]);
    assert_eq!(forward["can_redo"], false);
}

/// A mistaken rewind followed by a stray tap still loses nothing.
#[tokio::test]
async fn a_rewound_game_survives_later_events() {
    let app = test_app();
    day_with_four(&app).await;
    let before = state(&app).await;
    post_ok(&app, "/game/rewind", json!({ "to_version": 2 })).await;
    post_ok(&app, "/characters/add", json!({ "name": "Spy" })).await;
    assert_eq!(state(&app).await["can_redo"], false);

    post_ok(&app, "/game/undo", json!({})).await;
    let undone = get_ok(&app, "/game/undone").await;
    let branches = undone["branches"].as_array().unwrap();
    assert_eq!(branches.len(), 2);
    assert_eq!(branches[0]["events"], json!(["Added Spy to role pool"]));
    let id = text(&branches[1]["id"]);
    let after = post_ok(&app, &format!("/game/redo?branch_id={id}"), json!({})).await;
    assert_eq!(after["state_tag"], before["state_tag"]);
    assert_eq!(after["players"], before["players"]);
}

#[tokio::test]
async fn saved_games_can_be_told_apart() {
    let app = test_app();
    day_with_four(&app).await;
    post_ok(&app, "/game/end", json!({ "winner": "good" })).await;
    let first = text(&state(&app).await["game_id"]);
    post_ok(
        &app,
        "/game/new",
        json!({ "script_name": "bad_moon_rising" }),
    )
    .await;

    let list = get_ok(&app, "/game/list").await;
    assert_eq!(list["game_ids"].as_array().unwrap().len(), 2);
    let games = list["games"].as_array().unwrap();
    assert_eq!(games[0]["script_name"], "bad_moon_rising");
    assert_eq!(games[0]["is_current"], true);
    assert_eq!(games[1]["id"], first.as_str());
    assert_eq!(games[1]["players"], json!(["Ann", "Bob", "Cat", "Dan"]));
    assert_eq!(games[1]["winner"], "good");
    assert_eq!(games[1]["day_number"], 1);
}

#[tokio::test]
async fn two_devices_can_count_one_vote() {
    let app = test_app();
    day_with_four(&app).await;
    let hand = |name: &str, voting: bool| {
        let body = json!({ "player_name": name, "voting": voting });
        let app = &app;
        async move { post(app, "/game/vote/voter", body).await }
    };
    assert_eq!(hand("Ann", true).await.1["code"], "no_vote_open");
    post_ok(
        &app,
        "/game/vote/start",
        json!({ "player_name": "Bob", "nominator": "Cat" }),
    )
    .await;
    let (a, b, c) = tokio::join!(hand("Ann", true), hand("Cat", true), hand("Ann", true));
    assert!([a.0, b.0, c.0].iter().all(|s| *s == StatusCode::OK));
    hand("Dan", true).await;
    let (_, body) = hand("Dan", false).await;
    let vote = &body["vote_in_progress"];
    let mut voters: Vec<String> = serde_json::from_value(vote["voters"].clone()).unwrap();
    voters.sort();
    assert_eq!(voters, ["Ann", "Cat"]);
    assert_eq!(vote["votes"], 2);
    assert_eq!(vote["votes_needed"], 2);
    assert_eq!(hand("Eve", true).await.1["code"], "player_not_found");

    // The confirm can carry the voters it is based on.
    let done = post_ok(&app, "/game/vote/confirm", json!({ "voters": ["Dan"] })).await;
    assert_eq!(done["nominations_today"][0]["voters"], json!(["Dan"]));
    assert_eq!(done["outcome"], "block_unchanged");
}

#[tokio::test]
async fn vote_reminders_are_counted() {
    let app = test_app();
    day_with_four(&app).await;
    for (name, effect) in [("Ann", "3 Votes"), ("Cat", "Negative Vote")] {
        post_ok(
            &app,
            "/players/add_status_effect",
            json!({ "name": name, "status_effect": effect }),
        )
        .await;
    }
    post_ok(&app, "/game/vote/start", json!({ "player_name": "Bob" })).await;
    let votes = |voters: Value| {
        let app = &app;
        async move {
            let state = post_ok(app, "/game/vote/voters", json!({ "voters": voters })).await;
            state["vote_in_progress"]["votes"].as_u64().unwrap()
        }
    };
    assert_eq!(votes(json!(["Ann", "Dan"])).await, 4);
    assert_eq!(votes(json!(["Cat"])).await, 0);
    assert_eq!(votes(json!(["Ann", "Cat"])).await, 2);
    let done = post_ok(&app, "/game/vote/confirm", json!({})).await;
    assert_eq!(done["nominations_today"][0]["votes"], 2);
    assert_eq!(done["outcome"], "on_the_block");

    // The storyteller's own total wins, and exiles count hands.
    let done = post_ok(
        &app,
        "/game/nominations",
        json!({ "player_name": "Cat", "voters": ["Ann"], "votes": 1 }),
    )
    .await;
    assert_eq!(done["nominations_today"][1]["votes"], 1);
    post_ok(
        &app,
        "/players/add_traveler",
        json!({ "name": "Tom", "traveler": "Beggar" }),
    )
    .await;
    let done = post_ok(
        &app,
        "/game/nominations",
        json!({ "player_name": "Tom", "voters": ["Ann"] }),
    )
    .await;
    assert_eq!(done["exiles_today"][0]["votes"], 1);
}

#[tokio::test]
async fn every_error_has_a_code() {
    let app = test_app();
    day_with_four(&app).await;
    for (method, uri, body, code) in [
        ("POST", "/game/day/begin", json!({}), "wrong_phase"),
        (
            "POST",
            "/players/add",
            json!({ "name": "Ann" }),
            "name_taken",
        ),
        (
            "POST",
            "/players/add",
            json!({ "name": "Eve" }),
            "no_roles_left",
        ),
        ("POST", "/players/add", json!({}), "invalid_request"),
        (
            "POST",
            "/players/remove",
            json!({ "name": "Eve" }),
            "player_not_found",
        ),
        (
            "POST",
            "/game/rewind",
            json!({ "to_version": 99 }),
            "invalid_version",
        ),
        (
            "POST",
            "/game/load",
            json!({ "game_id": "x" }),
            "game_not_found",
        ),
        // Raised by the framework, not by our handlers.
        ("GET", "/timer/set/soon", json!({}), "invalid_request"),
        ("DELETE", "/game/state", json!({}), "invalid_request"),
    ] {
        let (status, error) = send(&app, method, uri, &[], body).await;
        assert!(status.is_client_error(), "{uri}");
        assert_eq!(error["code"], code, "{uri}: {error}");
        assert!(!error["detail"].as_str().unwrap().is_empty());
    }
}

/// Client code gets generated from this.
#[tokio::test]
async fn the_spec_describes_every_reply() {
    let app = test_app();
    let spec = get_ok(&app, "/openapi.json").await;
    let mut ids = std::collections::HashSet::new();
    for (path, item) in spec["paths"].as_object().unwrap() {
        for (method, operation) in item.as_object().unwrap() {
            let id = text(&operation["operationId"]);
            assert!(ids.insert(id.clone()), "{id} is used twice");
            for (status, response) in operation["responses"].as_object().unwrap() {
                assert!(
                    response["content"].is_object(),
                    "{method} {path}: {status} has no body"
                );
            }
            let has_key = operation["parameters"]
                .as_array()
                .is_some_and(|ps| ps.iter().any(|p| p["name"] == "Idempotency-Key"));
            assert_eq!(has_key, method == "post", "{method} {path}");
        }
    }
    let stream = &spec["paths"]["/game/stream"]["get"]["responses"]["200"]["content"];
    assert_eq!(
        stream["text/event-stream"]["schema"]["$ref"],
        "#/components/schemas/GameStateResponse"
    );
    // Every schema that is pointed to exists.
    let schemas = spec["components"]["schemas"].as_object().unwrap();
    let raw = spec.to_string();
    for reference in raw.split("#/components/schemas/").skip(1) {
        let name = reference.split('"').next().unwrap();
        assert!(schemas.contains_key(name), "missing schema {name}");
    }
}

/// The first reader opens a game when none is open. That must not replace one
/// that another device starts at the same moment.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_game_started_as_the_server_wakes_is_kept() {
    for _ in 0..200 {
        let app = test_app();
        let readers: Vec<_> = (0..3)
            .map(|_| {
                let app = app.clone();
                tokio::spawn(async move { state(&app).await })
            })
            .collect();
        let started = json!({ "script_name": "sects_and_violets" });
        let (status, _) = post(&app, "/game/new", started).await;
        assert_eq!(status, StatusCode::OK);
        for reader in readers {
            reader.await.unwrap();
        }
        let script = get_ok(&app, "/game/script/name").await;
        assert_eq!(script, "sects_and_violets");
    }
}
