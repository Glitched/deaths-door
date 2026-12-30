#![allow(dead_code)] // Not every test uses all of it.

use std::path::PathBuf;
use std::time::Duration;

use deaths_door::routes::game::{GameStateBase, GameStateResponse};
use deaths_door_tablet::link::Update;
use deaths_door_tablet::session::Session;
use deaths_door_tablet::ui::story::Story;
use serde_json::{Value, json};

/// A folder of its own for each test, gone afterwards.
pub struct Folder(pub PathBuf);

impl Folder {
    pub fn new(name: &str) -> Self {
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
pub fn wait_for(session: &Session, wanted: impl Fn(&Update) -> bool) -> Update {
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

pub fn post(url: &str, path: &str, body: Value) {
    let runtime = tokio::runtime::Runtime::new().unwrap();
    runtime.block_on(async {
        let request = reqwest::Client::new().post(format!("{url}{path}"));
        let reply = request.json(&body).send().await.unwrap();
        let (status, text) = (reply.status(), reply.text().await.unwrap());
        assert!(status.is_success(), "{path} {body}: {text}");
    });
}

/// A hosted game to ask things about.
pub struct Table {
    session: Session,
    _folder: Folder,
}

impl Table {
    /// A game on its second night, unless `first` is set.
    pub fn new(name: &str, script: &str, players: &[(&str, &str)], first: bool) -> Self {
        let folder = Folder::new(name);
        let session = Session::host(&folder.0.join("games.db"), 0).unwrap();
        let table = Self {
            session,
            _folder: folder,
        };
        table.post("/game/new", json!({ "script_name": script }));
        for (name, role) in players {
            table.post("/characters/add", json!({ "name": role }));
            table.post("/players/add", json!({ "name": name }));
        }
        if !first {
            table.post("/game/day/begin", json!({}));
            table.post("/game/night/begin", json!({}));
        }
        table
    }

    pub fn post(&self, path: &str, body: Value) {
        post(&self.session.url, path, body);
    }

    pub fn mark(&self, name: &str, effect: &str, source: &str) {
        self.post(
            "/players/add_status_effect",
            json!({ "name": name, "status_effect": effect, "source": source }),
        );
    }

    pub fn game(&self) -> GameStateBase {
        self.state().base
    }

    pub fn state(&self) -> GameStateResponse {
        let runtime = tokio::runtime::Runtime::new().unwrap();
        runtime.block_on(async {
            let reply = reqwest::get(format!("{}/game/state", self.session.url));
            reply.await.unwrap().json().await.unwrap()
        })
    }
}

impl Table {
    pub fn story(&self) -> Story {
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let history = runtime.block_on(async {
            let reply = reqwest::get(format!("{}/game/history", self.session.url));
            reply.await.unwrap().json().await.unwrap()
        });
        Story::read(history).unwrap()
    }
}
