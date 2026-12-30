//! Player API output model.

use serde::{Deserialize, Serialize};

use crate::alignment::Alignment;
use crate::character::CharacterOut;
use crate::status_effect::{PlayerId, ReminderOut};

/// How the town takes a player to have died.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum DeathCause {
    Night,
    /// By day, but not executed: the Slayer's shot, say.
    Day,
    Executed,
    Exiled,
}

/// When and how a player died.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct Death {
    pub cause: DeathCause,
    /// Which day, or which night: night 2 is the one after day 1.
    pub number: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, utoipa::ToSchema)]
pub struct PlayerOut {
    /// Identifies the player for the whole game, across renames.
    #[schema(value_type = u32)]
    pub id: PlayerId,
    /// Position in the circle, clockwise from 1.
    pub seat: usize,
    pub name: String,
    /// The character the player holds and believes they are. The Drunk and the
    /// Lunatic carry an "Is the ..." reminder.
    pub character: CharacterOut,
    /// The name of the character they really are, which differs from
    /// `character` for the Drunk and the Lunatic.
    pub true_character: String,
    /// Why their ability may not work right now, e.g. "Alice is poisoned".
    /// Empty when they are sober and healthy.
    pub impairments: Vec<String>,
    pub alignment: Alignment,
    /// Whether the player registers as alive to the town.
    pub is_alive: bool,
    /// The player registers as dead but is really alive (a Zombuul).
    pub secretly_alive: bool,
    /// When and how they died, unless they register as alive. A death at night
    /// is a secret while they are in `deaths_to_announce`.
    #[serde(default)]
    pub death: Option<Death>,
    pub has_used_dead_vote: bool,
    /// The nearest living players counter-clockwise and clockwise.
    pub living_neighbors: Vec<String>,
    /// Reminder names; see `reminders` for where each came from.
    pub status_effects: Vec<String>,
    pub reminders: Vec<ReminderOut>,
}
