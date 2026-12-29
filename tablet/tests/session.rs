//! Hosting, connecting, and noticing when a server comes and goes.

use std::path::PathBuf;
use std::time::Duration;

use deaths_door_tablet::link::{Frames, Update};
use deaths_door_tablet::session::{Session, server_url};
use deaths_door_tablet::settings::Settings;

/// A folder of its own for each test, gone afterwards.
struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let folder =
            std::env::temp_dir().join(format!("deaths-door-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        Self(folder)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// The first update `wanted` accepts, within 10 seconds.
fn wait_for(session: &Session, wanted: impl Fn(&Update) -> bool) -> Update {
    let runtime = tokio::runtime::Runtime::new().unwrap();
    runtime.block_on(async {
        tokio::time::timeout(Duration::from_secs(10), async {
            loop {
                let update = session.updates.recv().await.unwrap();
                if wanted(&update) {
                    return update;
                }
            }
        })
        .await
        .expect("the update never came")
    })
}

fn post(url: &str, path: &str, body: serde_json::Value) {
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let reply = runtime.block_on(
        reqwest::Client::new()
            .post(format!("{url}{path}"))
            .json(&body)
            .send(),
    );
    assert!(reply.unwrap().status().is_success(), "{path}");
}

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
    post(
        &host.url,
        "/characters/add",
        serde_json::json!({ "name": "Empath" }),
    );
    post(
        &host.url,
        "/players/add",
        serde_json::json!({ "name": "Erin" }),
    );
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
