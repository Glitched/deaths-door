//! Who has looked at their role on a phone. Not part of the game's history, so
//! that undoing something else never takes a look back.

use std::sync::{Arc, Mutex};

use uuid::Uuid;

use crate::game_manager::GameManager;
use crate::game_state::GameState;
use crate::lock::LockExt;
use crate::status_effect::PlayerId;

pub struct RoleLooks {
    /// For one game at a time.
    inner: Mutex<(Uuid, Vec<PlayerId>)>,
    manager: Arc<GameManager>,
}

impl RoleLooks {
    pub fn new(manager: Arc<GameManager>) -> Self {
        RoleLooks {
            inner: Mutex::new((Uuid::nil(), Vec::new())),
            manager,
        }
    }

    /// Who has looked, by name, in the order they did.
    pub fn names(&self, game: &GameState) -> Vec<String> {
        let inner = self.inner.lock_recover();
        if inner.0 != game.game_id {
            return Vec::new();
        }
        let player = |id| game.players.iter().find(|p| p.id == id);
        let looked = inner.1.iter().filter_map(|id| player(*id));
        looked.map(|p| p.name.clone()).collect()
    }

    /// Note that a player has looked, and broadcast it.
    pub async fn add(&self, game: Uuid, player: PlayerId) {
        {
            let mut inner = self.inner.lock_recover();
            if inner.0 != game {
                *inner = (game, Vec::new());
            }
            if inner.1.contains(&player) {
                return;
            }
            inner.1.push(player);
        }
        self.manager.notify_current().await;
    }
}
