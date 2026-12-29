//! Ephemeral live-vote state: the running tally shown on the overlay while
//! hands go around the circle.
//!
//! Like the timer, this is broadcast state, not game history — only the
//! *confirmed* nomination becomes an event. Every change re-broadcasts the
//! game state so SSE subscribers (the projector overlay) see the tally climb.

use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::game_manager::GameManager;
use crate::game_state::GameState;
use crate::lock::LockExt;

/// The open tally as stored here.
#[derive(Debug, Clone)]
pub struct VoteTally {
    pub player_name: String,
    pub nominator: Option<String>,
    pub is_exile: bool,
    pub voters: Vec<String>,
}

impl VoteTally {
    pub fn to_out(&self, game: &GameState) -> VoteInProgress {
        VoteInProgress {
            player_name: self.player_name.clone(),
            nominator: self.nominator.clone(),
            is_exile: self.is_exile,
            voters: self.voters.clone(),
            votes: game.count_votes(&self.voters, self.is_exile),
            votes_needed: if self.is_exile {
                game.exile_threshold() as u32
            } else {
                game.votes_to_take_block()
            },
        }
    }
}

/// A vote currently being tallied, surfaced in `/game/state` and SSE frames.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct VoteInProgress {
    /// The nominated player.
    pub player_name: String,
    /// Who nominated them, if recorded.
    pub nominator: Option<String>,
    /// The nominee is a traveler, so this is a call for exile: every player may
    /// support it and no dead votes are spent.
    pub is_exile: bool,
    /// Voters selected so far.
    pub voters: Vec<String>,
    /// What their votes count for, with the Bureaucrat's and Thief's reminders
    /// applied. This is the total the confirm records unless told otherwise.
    pub votes: u32,
    /// The total that puts the nominee on the block, or exiles a traveler.
    pub votes_needed: u32,
}

pub struct VoteSession {
    inner: Mutex<Option<VoteTally>>,
    manager: Arc<GameManager>,
}

impl VoteSession {
    pub fn new(manager: Arc<GameManager>) -> Self {
        VoteSession {
            inner: Mutex::new(None),
            manager,
        }
    }

    /// The vote being tallied right now, if any.
    pub fn current(&self) -> Option<VoteTally> {
        self.inner.lock_recover().clone()
    }

    /// Start (or restart) a tally for a nominee and broadcast the change.
    pub async fn start(&self, player_name: String, nominator: Option<String>, is_exile: bool) {
        *self.inner.lock_recover() = Some(VoteTally {
            player_name,
            nominator,
            is_exile,
            voters: Vec::new(),
        });
        self.manager.notify_current().await;
    }

    /// Change the selected voters and broadcast; false if no vote is open.
    pub async fn update_voters(&self, update: impl FnOnce(&mut Vec<String>)) -> bool {
        {
            let mut inner = self.inner.lock_recover();
            let Some(tally) = inner.as_mut() else {
                return false;
            };
            update(&mut tally.voters);
        }
        self.manager.notify_current().await;
        true
    }

    /// Follow a player rename, silently (the rename itself broadcasts).
    pub fn rename(&self, old_name: &str, new_name: &str) {
        if let Some(session) = self.inner.lock_recover().as_mut() {
            for name in std::iter::once(&mut session.player_name)
                .chain(session.nominator.iter_mut())
                .chain(session.voters.iter_mut())
            {
                if name == old_name {
                    *name = new_name.to_string();
                }
            }
        }
    }

    /// Clear the tally and broadcast (used by the explicit cancel endpoint).
    pub async fn cancel(&self) -> Option<VoteTally> {
        let taken = self.inner.lock_recover().take();
        if taken.is_some() {
            self.manager.notify_current().await;
        }
        taken
    }

    /// Clear without broadcasting — for callers about to dispatch an event
    /// (the dispatch broadcast will already carry the cleared tally).
    pub fn clear_silent(&self) -> Option<VoteTally> {
        self.inner.lock_recover().take()
    }

    /// Put a tally back (e.g. a confirm that failed validation), silently.
    pub fn restore(&self, session: VoteTally) {
        *self.inner.lock_recover() = Some(session);
    }
}
