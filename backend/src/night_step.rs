//! A step in the night phase for the storyteller to follow.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct NightStep {
    pub name: String,
    pub description: String,
    #[serde(default)]
    pub always_show: bool,
    #[serde(default)]
    pub show_when_dead: bool,
    /// Show after a player stopped being this character since the last dawn.
    #[serde(default, skip_serializing)]
    pub show_when_changed: bool,
    /// The most players that are picked at this step, by the player or by you.
    #[serde(default)]
    pub choose: u32,
    #[serde(default, skip_serializing)]
    pub wakes: Wakes,
}

/// Who opens their eyes for a step.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Wakes {
    /// Whoever holds the character the step is named after.
    #[default]
    Holder,
    Nobody,
    Demon,
    Minions,
}
