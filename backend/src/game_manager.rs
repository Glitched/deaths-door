//! Game manager with event-sourcing dispatch pattern.
//!
//! Requests go through [`GameManager::execute`], which under one lock:
//! 1. Validates the command against the current state and decides on an event,
//! 2. Applies it to produce a new state,
//! 3. Persists the event to SQLite,
//! 4. Updates the in-memory cache and notifies SSE subscribers.
//!
//! [`GameManager::dispatch`] does the same for an event that needs no checks.

use chrono::{DateTime, Utc};
use serde::Serialize;
use tokio::sync::{broadcast, Mutex};
use utoipa::ToSchema;
use uuid::Uuid;

use crate::apply::{apply, replay};
use crate::error::GameError;
use crate::event_store::{EventStore, UndoneBranch};
use crate::events::{EventPayload, GameEvent};
use crate::game_state::GameState;

struct Inner {
    store: EventStore,
    state: Option<GameState>,
    /// Goes up with everything clients can see change, including the timer and
    /// an open vote. Starts from the clock so it keeps rising across restarts.
    revision: u64,
    can_redo: bool,
}

/// The current game with what's needed to describe it to a client.
pub struct Snapshot {
    pub state: GameState,
    pub revision: u64,
    pub can_redo: bool,
}

/// A saved game, for choosing one to load.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct GameSummary {
    pub id: Uuid,
    pub script_name: String,
    /// Player names in seating order.
    pub players: Vec<String>,
    pub started_at: DateTime<Utc>,
    pub last_played_at: DateTime<Utc>,
    /// How many days have begun.
    pub day_number: u32,
    /// "good" or "evil" once the game has ended.
    pub winner: Option<String>,
    pub version: i64,
    /// Whether this is the game being played now.
    pub is_current: bool,
}

/// The state on either side of a command.
pub struct Transition {
    pub before: GameState,
    pub after: GameState,
}

pub struct GameManager {
    inner: Mutex<Inner>,
    tx: broadcast::Sender<GameState>,
    /// Serializes lazy initialization in `get_state` so concurrent first
    /// requests (overlay SSE, iOS, timer) don't each create/load a game.
    init_lock: Mutex<()>,
}

impl GameManager {
    pub fn new(store: EventStore) -> Self {
        let (tx, _rx) = broadcast::channel(128);
        GameManager {
            inner: Mutex::new(Inner {
                store,
                state: None,
                revision: Utc::now().timestamp_millis().max(0) as u64,
                can_redo: false,
            }),
            tx,
            init_lock: Mutex::new(()),
        }
    }

    /// Subscribe to state changes (used by the SSE stream).
    pub fn subscribe(&self) -> broadcast::Receiver<GameState> {
        self.tx.subscribe()
    }

    /// Re-broadcast the current state to SSE subscribers without a mutation.
    /// Used by the timer to push per-second updates over the same stream.
    pub async fn notify_current(&self) {
        let mut inner = self.inner.lock().await;
        if let Some(state) = inner.state.clone() {
            self.publish(&mut inner, state);
        }
    }

    /// Make `state` the current one and tell subscribers.
    fn publish(&self, inner: &mut Inner, state: GameState) {
        inner.revision += 1;
        inner.state = Some(state.clone());
        // Non-blocking; ignored if there are no subscribers.
        let _ = self.tx.send(state);
    }

    /// Rebuild a game from its events and make it the current one.
    fn open(&self, inner: &mut Inner, game_id: Uuid) -> Result<GameState, GameError> {
        let events = inner.store.get_events(game_id, None)?;
        if events.is_empty() {
            return Err(GameError::GameNotFound(game_id));
        }
        let state = replay(&events)?;
        inner.can_redo = !inner
            .store
            .get_undone(game_id, state.last_event)?
            .is_empty();
        self.publish(inner, state.clone());
        Ok(state)
    }

    /// The current game (loading one if needed) with its revision.
    pub async fn snapshot(&self) -> Result<Snapshot, GameError> {
        self.get_state().await?;
        let inner = self.inner.lock().await;
        Ok(Snapshot {
            state: inner.state.clone().ok_or(GameError::NoActiveGame)?,
            revision: inner.revision,
            can_redo: inner.can_redo,
        })
    }

    /// Get the current game state, or an error if no game is active.
    pub async fn state(&self) -> Result<GameState, GameError> {
        self.inner
            .lock()
            .await
            .state
            .clone()
            .ok_or(GameError::NoActiveGame)
    }

    pub async fn has_active_game(&self) -> bool {
        self.inner.lock().await.state.is_some()
    }

    /// Atomically apply and persist an event. Returns the new state.
    pub async fn dispatch(&self, payload: EventPayload) -> Result<GameState, GameError> {
        let mut inner = self.inner.lock().await;
        let current = inner.state.clone().ok_or(GameError::NoActiveGame)?;
        self.commit(&mut inner, &current, payload)
    }

    /// Validate a command against the current state and record the event it
    /// decides on, all under one lock so two requests can't both pass the same
    /// check. `decide` returns `None` when there is nothing to record.
    pub async fn execute<E, F>(&self, decide: F) -> Result<Transition, E>
    where
        E: From<GameError>,
        F: FnOnce(&GameState) -> Result<Option<EventPayload>, E>,
    {
        self.get_state().await?; // make sure a game is loaded
        let mut inner = self.inner.lock().await;
        let before = inner.state.clone().ok_or(GameError::NoActiveGame)?;
        let after = match decide(&before)? {
            Some(payload) => self.commit(&mut inner, &before, payload)?,
            None => before.clone(),
        };
        Ok(Transition { before, after })
    }

    fn commit(
        &self,
        inner: &mut Inner,
        current: &GameState,
        payload: EventPayload,
    ) -> Result<GameState, GameError> {
        let event = GameEvent::new(current.game_id, current.version, payload);
        let new_state = apply(current, &event);
        inner.store.append(&event)?;
        // Nothing has been undone from an event that is brand new.
        inner.can_redo = false;
        self.publish(inner, new_state.clone());
        Ok(new_state)
    }

    /// Get the current game state, auto-creating/loading if none exists.
    pub async fn get_state(&self) -> Result<GameState, GameError> {
        if let Some(state) = self.inner.lock().await.state.clone() {
            return Ok(state);
        }

        // Hold the init lock across the create/load decision; re-check once we
        // have it, since another task may have initialized while we waited.
        let _init = self.init_lock.lock().await;
        if let Some(state) = self.inner.lock().await.state.clone() {
            return Ok(state);
        }

        if sample_game_enabled() {
            self.create_sample_game().await?;
        } else {
            let most_recent = self.inner.lock().await.store.get_most_recent_game_id()?;
            if let Some(game_id) = most_recent {
                self.load_game(game_id).await?;
            } else {
                self.create_game("trouble_brewing").await?;
            }
        }
        self.state().await
    }

    pub async fn create_game(&self, script_name: &str) -> Result<GameState, GameError> {
        let mut inner = self.inner.lock().await;
        let game_id = Uuid::new_v4();
        let event = GameEvent {
            id: Uuid::new_v4(),
            game_id,
            sequence: 0,
            timestamp: Utc::now(),
            payload: EventPayload::GameCreated {
                script_name: script_name.to_string(),
            },
        };
        let initial = GameState::initial(game_id, "");
        let new_state = apply(&initial, &event);
        inner.store.append(&event)?;
        inner.can_redo = false;
        self.publish(&mut inner, new_state.clone());
        Ok(new_state)
    }

    pub async fn load_game(&self, game_id: Uuid) -> Result<GameState, GameError> {
        let mut inner = self.inner.lock().await;
        self.open(&mut inner, game_id)
    }

    /// Go back to an earlier version. What came after it can be redone.
    pub async fn rewind(&self, to_version: i64) -> Result<GameState, GameError> {
        let mut inner = self.inner.lock().await;
        let current = inner.state.clone().ok_or(GameError::NoActiveGame)?;
        if to_version < 1 || to_version > current.version {
            return Err(GameError::InvalidVersion(format!(
                "Invalid version {to_version} (current: {})",
                current.version
            )));
        }
        inner
            .store
            .undo_after_sequence(current.game_id, to_version - 1)?;
        self.open(&mut inner, current.game_id)
    }

    /// Take back the last event.
    pub async fn undo(&self) -> Result<GameState, GameError> {
        let version = self.get_state().await?.version;
        self.rewind(version - 1).await
    }

    /// What was undone from the current point, latest first.
    pub async fn get_undone(&self) -> Result<Vec<UndoneBranch>, GameError> {
        let inner = self.inner.lock().await;
        let current = inner.state.as_ref().ok_or(GameError::NoActiveGame)?;
        Ok(inner
            .store
            .get_undone(current.game_id, current.last_event)?)
    }

    /// Restore what was undone from the current point: the latest branch, or a
    /// chosen one.
    pub async fn redo(&self, branch: Option<Uuid>) -> Result<GameState, GameError> {
        let mut inner = self.inner.lock().await;
        let current = inner.state.clone().ok_or(GameError::NoActiveGame)?;
        let undone = inner
            .store
            .get_undone(current.game_id, current.last_event)?
            .into_iter()
            .find(|b| branch.is_none_or(|id| b.id == id))
            .ok_or(GameError::NothingToRedo)?;
        inner.store.redo(&undone)?;
        self.open(&mut inner, current.game_id)
    }

    pub async fn fork(&self, from_version: i64) -> Result<GameState, GameError> {
        let mut inner = self.inner.lock().await;
        let current = inner.state.clone().ok_or(GameError::NoActiveGame)?;
        if from_version < 1 || from_version > current.version {
            return Err(GameError::InvalidVersion(format!(
                "Invalid version {from_version} (current: {})",
                current.version
            )));
        }
        let new_game_id = inner.store.fork_game(current.game_id, from_version - 1)?;
        self.open(&mut inner, new_game_id)
    }

    pub async fn get_history(&self) -> Result<Vec<GameEvent>, GameError> {
        let inner = self.inner.lock().await;
        let current = inner.state.clone().ok_or(GameError::NoActiveGame)?;
        Ok(inner.store.get_events(current.game_id, None)?)
    }

    pub async fn list_games(&self) -> Result<Vec<Uuid>, GameError> {
        Ok(self.inner.lock().await.store.get_all_game_ids()?)
    }

    /// Every saved game, most recently played first. One that can't be read is
    /// left out, so it doesn't hide the others.
    pub async fn game_summaries(&self) -> Result<Vec<GameSummary>, GameError> {
        let inner = self.inner.lock().await;
        let current = inner.state.as_ref().map(|s| s.game_id);
        let mut summaries = Vec::new();
        for id in inner.store.get_games_by_recency()? {
            let events = match inner.store.get_events(id, None) {
                Ok(events) => events,
                Err(e) => {
                    tracing::warn!("leaving game {id} out of the list: {e}");
                    continue;
                }
            };
            let (Some(first), Some(last)) = (events.first(), events.last()) else {
                continue;
            };
            let state = replay(&events)?;
            summaries.push(GameSummary {
                id,
                started_at: first.timestamp,
                last_played_at: last.timestamp,
                players: state.players.iter().map(|p| p.name.clone()).collect(),
                day_number: state.day_number,
                version: state.version,
                is_current: current == Some(id),
                script_name: state.script_name,
                winner: state.winner,
            });
        }
        Ok(summaries)
    }

    async fn create_sample_game(&self) -> Result<(), GameError> {
        self.create_game("trouble_brewing").await?;

        let roles = [
            "Imp",
            "Baron",
            "Poisoner",
            "Scarlet Woman", // evil
            "Recluse",
            "Librarian",
            "Empath",
            "Investigator", // good
            "Mayor",
            "Fortune Teller",
            "Slayer",
            "Monk",
            "Virgin", // good
        ];
        self.dispatch(EventPayload::RolesIncluded {
            names: roles.iter().map(|s| s.to_string()).collect(),
        })
        .await?;

        let players = [
            ("Ryan", "Baron", "evil"),
            ("Yash", "Virgin", "good"),
            ("Other Ryan", "Imp", "evil"),
            ("Other Yash", "Poisoner", "evil"),
            ("Yet Another Ryan", "Scarlet Woman", "evil"),
            ("Yet Another Yash", "Recluse", "good"),
            ("Even More Ryan", "Librarian", "good"),
            ("Even More Yash", "Empath", "good"),
            ("Even Even More Ryan", "Mayor", "good"),
            ("Even Even More Yash", "Fortune Teller", "good"),
            ("Claude", "Monk", "good"),
        ];
        for (name, role, alignment) in players {
            self.dispatch(EventPayload::PlayerAdded {
                player_name: name.to_string(),
                character_name: role.to_string(),
                alignment: alignment.to_string(),
            })
            .await?;
        }

        for (player, effect) in [
            ("Yash", "Drunk"),
            ("Yash", "No Ability"),
            ("Ryan", "Is The Demon"),
        ] {
            self.dispatch(EventPayload::StatusEffectAdded {
                player_name: player.to_string(),
                effect: effect.to_string(),
                source: None,
                expires: None,
            })
            .await?;
        }

        self.dispatch(EventPayload::PlayerAliveSet {
            player_name: "Yash".to_string(),
            is_alive: false,
            secretly_alive: false,
            cleared_effects: Vec::new(),
        })
        .await?;
        self.dispatch(EventPayload::DeadVoteUsedSet {
            player_name: "Yash".to_string(),
            has_used_dead_vote: true,
        })
        .await?;

        Ok(())
    }
}

fn sample_game_enabled() -> bool {
    std::env::var("SAMPLE_GAME")
        .map(|v| matches!(v.to_lowercase().as_str(), "1" | "true"))
        .unwrap_or(false)
}
