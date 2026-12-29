//! Status effects (reminder tokens) applied to players.

use serde::{Deserialize, Serialize};

/// Identifies a player for the whole game, across renames and seat changes.
/// Assigned in join order and never reused.
pub type PlayerId = u32;

/// Reminder marking the player who is really the Drunk. They hold (and see) an
/// ordinary Townsfolk character.
pub const IS_THE_DRUNK: &str = "Is the Drunk";
/// Reminder marking the player who is really the Lunatic. They hold (and see) a
/// Demon character.
pub const IS_THE_LUNATIC: &str = "Is the Lunatic";

/// A single status effect applied to a character (API output model).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct StatusEffectOut {
    pub name: String,
    pub character_name: String,
}

/// When a reminder runs out on its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum Expiry {
    /// Removed when the next night begins.
    Dusk,
    /// Removed when the next day begins.
    Dawn,
}

/// How a character's reminder behaves, from the game data.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
pub struct EffectRule {
    #[serde(default)]
    pub expires: Option<Expiry>,
    /// The reminder that takes its place when it expires, for effects lasting
    /// several days ("Drunk 1" becomes "Drunk 2").
    #[serde(default)]
    pub becomes: Option<String>,
    /// Whether the reminder ends when its source dies or changes character.
    #[serde(default)]
    pub ends_with_source: bool,
}

/// A reminder on a player.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StatusEffect {
    pub name: String,
    /// The player whose ability caused it, if known.
    pub source: Option<PlayerId>,
    pub expires: Option<Expiry>,
}

/// A reminder on a player (API output model).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct ReminderOut {
    pub name: String,
    /// The player whose ability caused it, if known.
    pub source: Option<String>,
    /// When it is removed automatically; null means it stays until removed.
    pub expires: Option<Expiry>,
}
