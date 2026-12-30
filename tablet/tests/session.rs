//! Hosting, connecting, and noticing when a server comes and goes.

mod common;

use common::{Folder, post, wait_for};

use deaths_door::routes::game::GameStateResponse;
use deaths_door_tablet::link::{Failure, Frames, Request, Update};
use deaths_door_tablet::session::{Session, server_url};
use deaths_door_tablet::settings::Settings;
use serde_json::{Value, json};

fn has_players(update: &Update, count: usize) -> bool {
    matches!(update, Update::Game(state) if state.base.players.len() == count)
}

#[test]
fn a_hosted_game_is_shared_and_survives_a_restart() {
    let folder = Folder::new("host");
    let database = folder.0.join("saved/games.db");
    let host = Session::host(&database, 0).unwrap();
    let port = host.hosting.unwrap();
    wait_for(&host, |update| has_players(update, 0));

    // Another device connects to it, and both see a change.
    let other = Session::connect(&format!("127.0.0.1:{port}")).unwrap();
    wait_for(&other, |update| has_players(update, 0));
    post(&host.url, "/characters/add", json!({ "name": "Empath" }));
    post(&host.url, "/players/add", json!({ "name": "Erin" }));
    wait_for(&host, |update| has_players(update, 1));
    wait_for(&other, |update| has_players(update, 1));

    // The host leaves: the other device is told, and recovers by itself.
    drop(host);
    wait_for(&other, |update| matches!(update, Update::Lost(_)));
    let host = Session::host(&database, port).unwrap();
    wait_for(&host, |update| has_players(update, 1));
    wait_for(&other, |update| has_players(update, 1));
}

#[test]
fn a_port_in_use_is_reported() {
    let folder = Folder::new("port");
    let taken = std::net::TcpListener::bind("0.0.0.0:0").unwrap();
    let port = taken.local_addr().unwrap().port();
    let error = Session::host(&folder.0.join("games.db"), port)
        .err()
        .unwrap();
    assert_eq!(error.to_string(), format!("Port {port} is already in use"));
}

#[test]
fn an_unreachable_server_is_reported() {
    // Free, so nothing answers there.
    let port = {
        let free = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        free.local_addr().unwrap().port()
    };
    let session = Session::connect(&format!("127.0.0.1:{port}")).unwrap();
    let Update::Lost(reason) = wait_for(&session, |_| true) else {
        panic!("connected to nothing");
    };
    assert_eq!(reason, "Can't reach the server");
}

/// Waits for the reply to `requests`.
fn send(session: &Session, requests: Vec<Request>) -> Result<GameStateResponse, Failure> {
    session.send(requests).recv_blocking().unwrap()
}

#[test]
fn changes_are_made_in_order_and_the_rest_can_be_retried() {
    let folder = Folder::new("send");
    let host = Session::host(&folder.0.join("games.db"), 0).unwrap();
    let role = |name: &str| Request::new("/characters/add", json!({ "name": name }));
    let player = |name: &str| Request::new("/players/add", json!({ "name": name }));

    let requests = vec![role("Imp"), player("Alice"), player("Alice"), role("Chef")];
    let failure = send(&host, requests).err().unwrap();
    let left: Vec<_> = failure.left.iter().map(|r| r.path.as_ref()).collect();
    assert_eq!(left, ["/players/add", "/characters/add"]);
    assert!(!failure.reason.is_empty());

    // Sent twice, as when the first reply was lost. It happens once.
    let twice = role("Monk");
    let requests = vec![twice.clone(), player("Bob"), twice];
    let game = send(&host, requests).ok().unwrap().base;
    let players: Vec<_> = game.players.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(players, ["Alice", "Bob"]);
    let history = reqwest::get(format!("{}/game/history", host.url));
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let history: Value = runtime.block_on(async { history.await.unwrap().json().await.unwrap() });
    // The game, two roles, two players.
    assert_eq!(history["events"].as_array().unwrap().len(), 5);

    drop(host);
    let session = Session::connect("127.0.0.1:9").unwrap();
    let failure = send(&session, vec![player("Cara")]).err().unwrap();
    assert_eq!(failure.left.len(), 1);
    assert_eq!(failure.reason, "There is no connection to the game.");
}

#[test]
fn addresses_are_understood_as_people_type_them() {
    for (typed, url) in [
        ("192.168.1.20", "http://192.168.1.20:8000"),
        (" 192.168.1.20:9000 ", "http://192.168.1.20:9000"),
        ("http://192.168.1.20:8000/", "http://192.168.1.20:8000"),
        ("games.local", "http://games.local:8000"),
    ] {
        assert_eq!(server_url(typed).unwrap(), url);
    }
    for typed in [
        "",
        "192.168.1",
        "192.168.1.20:",
        "1.2.3.4:99999",
        "a b",
        "https://x",
    ] {
        assert!(server_url(typed).is_err(), "{typed}");
    }
}

#[test]
fn events_are_put_together_from_pieces() {
    let mut frames = Frames::default();
    assert!(frames.push(b"data: {\"a\"").is_empty());
    assert_eq!(frames.push(b":1}\n\n:\n\nda"), ["{\"a\":1}"]);
    assert_eq!(frames.push(b"ta: 2\n\ndata: 3\n\n"), ["2", "3"]);
    // A letter split between two pieces.
    let text = "data: Zoë\n\n".as_bytes();
    assert!(frames.push(&text[..9]).is_empty());
    assert_eq!(frames.push(&text[9..]), ["Zoë"]);
}

#[test]
fn settings_are_kept_and_damage_is_survived() {
    let folder = Folder::new("settings");
    assert_eq!(Settings::load(&folder.0), Settings::default());
    let settings = Settings {
        server: "192.168.1.20".into(),
    };
    settings.save(&folder.0).unwrap();
    assert_eq!(Settings::load(&folder.0), settings);
    std::fs::write(folder.0.join("settings.json"), "{").unwrap();
    assert_eq!(Settings::load(&folder.0), Settings::default());
}
