//! Event types and payload models for event sourcing.
//!
//! The Python codebase uses a Pydantic discriminated union keyed on a `type`
//! field. The Rust equivalent is an internally-tagged serde enum, which is
//! both more compact and exhaustively checked by the compiler.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::game_state::{ExecutionResult, JudgeRuling, NominationOutcome};
use crate::status_effect::Expiry;

/// A reminder removed as a consequence of another event. Stored as
/// `[player, effect]`, or `[player, effect, source]` when the source is known,
/// or as an object when another reminder takes its place.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "ClearedEffectWire", into = "ClearedEffectWire")]
pub struct ClearedEffect {
    pub player_name: String,
    pub effect: String,
    /// The player whose ability caused it. `None` clears only a reminder that
    /// has no recorded source.
    pub source: Option<String>,
    /// The reminder that takes its place (a multi-day effect counting its days).
    pub becomes: Option<NextEffect>,
}

impl ClearedEffect {
    /// One line on what happened to the reminder.
    pub fn describe(&self) -> String {
        match &self.becomes {
            Some(next) => format!(
                "{}: {} became {}",
                self.player_name, self.effect, next.effect
            ),
            None => format!("{} lost {}", self.player_name, self.effect),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NextEffect {
    pub effect: String,
    pub expires: Option<Expiry>,
}

#[derive(Serialize, Deserialize)]
#[serde(untagged)]
enum ClearedEffectWire {
    Replaced {
        player_name: String,
        effect: String,
        source: Option<String>,
        becomes: NextEffect,
    },
    Sourced(String, String, String),
    Unsourced(String, String),
}

impl From<ClearedEffectWire> for ClearedEffect {
    fn from(wire: ClearedEffectWire) -> Self {
        let (player_name, effect, source, becomes) = match wire {
            ClearedEffectWire::Replaced {
                player_name,
                effect,
                source,
                becomes,
            } => (player_name, effect, source, Some(becomes)),
            ClearedEffectWire::Sourced(p, e, s) => (p, e, Some(s), None),
            ClearedEffectWire::Unsourced(p, e) => (p, e, None, None),
        };
        ClearedEffect {
            player_name,
            effect,
            source,
            becomes,
        }
    }
}

impl From<ClearedEffect> for ClearedEffectWire {
    fn from(c: ClearedEffect) -> Self {
        match (c.becomes, c.source) {
            (Some(becomes), source) => ClearedEffectWire::Replaced {
                player_name: c.player_name,
                effect: c.effect,
                source,
                becomes,
            },
            (None, Some(s)) => ClearedEffectWire::Sourced(c.player_name, c.effect, s),
            (None, None) => ClearedEffectWire::Unsourced(c.player_name, c.effect),
        }
    }
}

/// A persisted game event payload. The `type` tag value matches the Python
/// `EventType` enum string values exactly, for wire/storage compatibility.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum EventPayload {
    GameCreated {
        script_name: String,
    },
    NightStepSet {
        step: String,
        /// Reminders that ran out, when the step begins a new day or night.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        cleared_effects: Vec<ClearedEffect>,
    },
    FirstNightSet {
        is_first_night: bool,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        cleared_effects: Vec<ClearedEffect>,
    },
    RoleVisibilitySet {
        should_reveal_roles: bool,
    },
    RoleIncluded {
        name: String,
    },
    RolesIncluded {
        names: Vec<String>,
    },
    RoleRemoved {
        name: String,
    },
    PlayerAdded {
        player_name: String,
        character_name: String,
        alignment: String,
    },
    TravelerAdded {
        player_name: String,
        traveler_name: String,
        alignment: String,
    },
    PlayerRemoved {
        player_name: String,
    },
    PlayerRenamed {
        old_name: String,
        new_name: String,
    },
    CharactersSwapped {
        name1: String,
        name2: String,
        /// Whether alignments moved along with the characters.
        #[serde(default)]
        swap_alignments: bool,
    },
    /// A player became a different character (e.g. Scarlet Woman → Imp).
    CharacterChanged {
        player_name: String,
        character_name: String,
        alignment: String,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        cleared_effects: Vec<ClearedEffect>,
    },
    /// The seating order was set: every player's name, clockwise.
    PlayersReordered {
        names: Vec<String>,
    },
    PlayerAliveSet {
        player_name: String,
        is_alive: bool,
        /// The player only registers as dead (a Zombuul's first death).
        #[serde(default)]
        secretly_alive: bool,
        #[serde(default)]
        cleared_effects: Vec<ClearedEffect>,
    },
    DeadVoteUsedSet {
        player_name: String,
        has_used_dead_vote: bool,
    },
    PlayerAlignmentSet {
        player_name: String,
        alignment: String,
    },
    StatusEffectAdded {
        player_name: String,
        effect: String,
        /// The player whose ability caused it, if known.
        #[serde(default)]
        source: Option<String>,
        #[serde(default)]
        expires: Option<Expiry>,
    },
    StatusEffectRemoved {
        player_name: String,
        effect: String,
        /// Remove only the reminder from this player; `None` removes every
        /// reminder with the name.
        #[serde(default)]
        source: Option<String>,
    },
    DemonBluffsSet {
        bluffs: Vec<String>,
    },
    ChoppingBlockSet {
        player_name: String,
        #[serde(default)]
        votes: Option<u32>,
    },
    ChoppingBlockCleared,
    /// Dawn breaks: the game enters the day phase.
    DayBegan {
        /// Reminders that ran out at dawn.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        cleared_effects: Vec<ClearedEffect>,
    },
    /// Dusk falls: the game enters the night phase; the day's nominations and
    /// chopping block are cleared.
    NightBegan {
        /// Reminders that ran out at dusk.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        cleared_effects: Vec<ClearedEffect>,
    },
    /// A night death was announced to the players.
    DeathAnnounced {
        player_name: String,
    },
    /// A nomination's vote was confirmed. `votes` is the counted total (it can
    /// differ from `voters.len()`, e.g. a Bureaucrat's triple vote).
    NominationRecorded {
        player_name: String,
        voters: Vec<String>,
        votes: u32,
        #[serde(default)]
        nominator: Option<String>,
        /// What the vote did, decided when it was confirmed so later rule
        /// changes can't alter it. Missing in older logs, where `apply` works
        /// it out.
        #[serde(default)]
        outcome: Option<NominationOutcome>,
        /// The Judge forced the result, spending their ability.
        #[serde(default)]
        judge: Option<JudgeRuling>,
    },
    /// Whose hands were up in one of today's nominations was corrected.
    NominationCorrected {
        player_name: String,
        voters: Vec<String>,
        votes: u32,
        /// What each of the day's nominations comes to now, in order.
        outcomes: Vec<NominationOutcome>,
    },
    /// The town voted on exiling a traveler. Not an execution: anyone may
    /// support it and no dead votes are spent.
    ExileRecorded {
        player_name: String,
        #[serde(default)]
        nominator: Option<String>,
        supporters: Vec<String>,
        votes: u32,
        exiled: bool,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        cleared_effects: Vec<ClearedEffect>,
    },
    /// The player on the chopping block was executed at the end of the day.
    PlayerExecuted {
        player_name: String,
        #[serde(default)]
        result: ExecutionResult,
        #[serde(default)]
        cleared_effects: Vec<ClearedEffect>,
    },
    /// The day closed without an execution.
    DayEnded,
    /// What the storyteller showed players at a night step. A note only: no
    /// rule depends on it.
    InfoShown {
        step: String,
        players: Vec<String>,
        shown: String,
    },
    /// The storyteller ended the game; `winner` is "good" or "evil".
    GameEnded {
        winner: String,
    },
    /// Whose characters the projector shows after the game.
    RolesRevealed {
        players: Vec<String>,
    },
}

impl EventPayload {
    /// The machine-readable event type string (matches Python `EventType`).
    pub fn event_type(&self) -> &'static str {
        match self {
            EventPayload::GameCreated { .. } => "game_created",
            EventPayload::NightStepSet { .. } => "night_step_set",
            EventPayload::FirstNightSet { .. } => "first_night_set",
            EventPayload::RoleVisibilitySet { .. } => "role_visibility_set",
            EventPayload::RoleIncluded { .. } => "role_included",
            EventPayload::RolesIncluded { .. } => "roles_included",
            EventPayload::RoleRemoved { .. } => "role_removed",
            EventPayload::PlayerAdded { .. } => "player_added",
            EventPayload::TravelerAdded { .. } => "traveler_added",
            EventPayload::PlayerRemoved { .. } => "player_removed",
            EventPayload::PlayerRenamed { .. } => "player_renamed",
            EventPayload::CharactersSwapped { .. } => "characters_swapped",
            EventPayload::CharacterChanged { .. } => "character_changed",
            EventPayload::PlayersReordered { .. } => "players_reordered",
            EventPayload::PlayerAliveSet { .. } => "player_alive_set",
            EventPayload::DeadVoteUsedSet { .. } => "dead_vote_used_set",
            EventPayload::PlayerAlignmentSet { .. } => "player_alignment_set",
            EventPayload::StatusEffectAdded { .. } => "status_effect_added",
            EventPayload::StatusEffectRemoved { .. } => "status_effect_removed",
            EventPayload::DemonBluffsSet { .. } => "demon_bluffs_set",
            EventPayload::ChoppingBlockSet { .. } => "chopping_block_set",
            EventPayload::ChoppingBlockCleared => "chopping_block_cleared",
            EventPayload::DayBegan { .. } => "day_began",
            EventPayload::NightBegan { .. } => "night_began",
            EventPayload::DeathAnnounced { .. } => "death_announced",
            EventPayload::NominationRecorded { .. } => "nomination_recorded",
            EventPayload::NominationCorrected { .. } => "nomination_corrected",
            EventPayload::ExileRecorded { .. } => "exile_recorded",
            EventPayload::PlayerExecuted { .. } => "player_executed",
            EventPayload::DayEnded => "day_ended",
            EventPayload::InfoShown { .. } => "info_shown",
            EventPayload::GameEnded { .. } => "game_ended",
            EventPayload::RolesRevealed { .. } => "roles_revealed",
        }
    }
}

/// A persisted event envelope wrapping a typed payload.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GameEvent {
    #[serde(default = "Uuid::new_v4")]
    pub id: Uuid,
    pub game_id: Uuid,
    pub sequence: i64,
    pub timestamp: DateTime<Utc>,
    pub payload: EventPayload,
}

impl GameEvent {
    pub fn new(game_id: Uuid, sequence: i64, payload: EventPayload) -> Self {
        GameEvent {
            id: Uuid::new_v4(),
            game_id,
            sequence,
            timestamp: Utc::now(),
            payload,
        }
    }
}

/// `" (cleared: Poisoned from Alice)"`, or nothing if no reminders ended.
fn describe_cleared(cleared: &[ClearedEffect]) -> String {
    let (replaced, ended): (Vec<_>, Vec<_>) = cleared.iter().partition(|c| c.becomes.is_some());
    let mut parts = Vec::new();
    if !ended.is_empty() {
        let effects: Vec<String> = ended
            .iter()
            .map(|c| format!("{} from {}", c.effect, c.player_name))
            .collect();
        parts.push(format!("cleared: {}", effects.join(", ")));
    }
    parts.extend(replaced.iter().map(|c| c.describe()));
    if parts.is_empty() {
        String::new()
    } else {
        format!(" ({})", parts.join("; "))
    }
}

/// Return a human-readable description of an event payload.
pub fn describe_event(payload: &EventPayload) -> String {
    match payload {
        EventPayload::GameCreated { script_name } => {
            format!("Game created with script {script_name}")
        }
        EventPayload::NightStepSet {
            step,
            cleared_effects,
        } => format!(
            "Night step set to {step}{}",
            describe_cleared(cleared_effects)
        ),
        EventPayload::FirstNightSet {
            is_first_night,
            cleared_effects,
        } => {
            let night = if *is_first_night {
                "first"
            } else {
                "subsequent"
            };
            format!("Set to {night} night{}", describe_cleared(cleared_effects))
        }
        EventPayload::RoleVisibilitySet {
            should_reveal_roles,
        } => {
            if *should_reveal_roles {
                "Roles revealed".to_string()
            } else {
                "Roles hidden".to_string()
            }
        }
        EventPayload::RoleIncluded { name } => format!("Added {name} to role pool"),
        EventPayload::RolesIncluded { names } => {
            format!("Added {} roles: {}", names.len(), names.join(", "))
        }
        EventPayload::RoleRemoved { name } => format!("Removed {name} from role pool"),
        EventPayload::PlayerAdded {
            player_name,
            character_name,
            ..
        } => format!("{player_name} joined as {character_name}"),
        EventPayload::TravelerAdded {
            player_name,
            traveler_name,
            ..
        } => format!("{player_name} joined as traveler {traveler_name}"),
        EventPayload::PlayerRemoved { player_name } => format!("{player_name} removed from game"),
        EventPayload::PlayerRenamed { old_name, new_name } => {
            format!("{old_name} renamed to {new_name}")
        }
        EventPayload::CharactersSwapped {
            name1,
            name2,
            swap_alignments,
        } => {
            let what = if *swap_alignments {
                "characters and alignments"
            } else {
                "characters"
            };
            format!("{name1} and {name2} swapped {what}")
        }
        EventPayload::CharacterChanged {
            player_name,
            character_name,
            alignment,
            cleared_effects,
        } => format!(
            "{player_name} became the {character_name} ({alignment}){}",
            describe_cleared(cleared_effects)
        ),
        EventPayload::PlayersReordered { names } => format!("Seating set to {}", names.join(", ")),
        EventPayload::PlayerAliveSet {
            player_name,
            is_alive,
            secretly_alive,
            cleared_effects,
        } => {
            let action = match (is_alive, secretly_alive) {
                (true, _) => "resurrected",
                (false, true) => "registers as dead but lives on",
                (false, false) => "died",
            };
            format!(
                "{player_name} {action}{}",
                describe_cleared(cleared_effects)
            )
        }
        EventPayload::DeadVoteUsedSet {
            player_name,
            has_used_dead_vote,
        } => {
            let verb = if *has_used_dead_vote {
                "used"
            } else {
                "recovered"
            };
            format!("{player_name} {verb} their dead vote")
        }
        EventPayload::PlayerAlignmentSet {
            player_name,
            alignment,
        } => {
            format!("{player_name} alignment changed to {alignment}")
        }
        EventPayload::StatusEffectAdded {
            player_name,
            effect,
            source,
            ..
        } => match source {
            Some(source) if source != player_name => {
                format!("{player_name} gained {effect} (from {source})")
            }
            _ => format!("{player_name} gained {effect}"),
        },
        EventPayload::StatusEffectRemoved {
            player_name,
            effect,
            ..
        } => format!("{player_name} lost {effect}"),
        EventPayload::DemonBluffsSet { bluffs } => {
            if bluffs.is_empty() {
                "Demon bluffs cleared".to_string()
            } else {
                format!("Demon bluffs set to {}", bluffs.join(", "))
            }
        }
        EventPayload::ChoppingBlockSet { player_name, votes } => match votes {
            Some(votes) => format!("{player_name} is on the chopping block with {votes} votes"),
            None => format!("{player_name} is on the chopping block"),
        },
        EventPayload::ChoppingBlockCleared => "Chopping block cleared".to_string(),
        EventPayload::DayBegan { cleared_effects } => {
            format!("Day began{}", describe_cleared(cleared_effects))
        }
        EventPayload::NightBegan { cleared_effects } => {
            format!("Night fell{}", describe_cleared(cleared_effects))
        }
        EventPayload::DeathAnnounced { player_name } => {
            format!("{player_name}'s death was announced")
        }
        EventPayload::NominationRecorded {
            player_name,
            voters,
            votes,
            nominator,
            judge,
            ..
        } => {
            let ruling = match judge {
                Some(JudgeRuling::Pass) => ", forced to pass by the Judge",
                Some(JudgeRuling::Fail) => ", forced to fail by the Judge",
                None => "",
            };
            let by = nominator
                .as_ref()
                .map(|n| format!(" by {n}"))
                .unwrap_or_default();
            format!(
                "{player_name} was nominated{by}: {votes} vote{} ({}){ruling}",
                if *votes == 1 { "" } else { "s" },
                voters.join(", ")
            )
        }
        EventPayload::NominationCorrected {
            player_name,
            voters,
            votes,
            ..
        } => format!(
            "The vote on {player_name} was corrected: {votes} vote{} ({})",
            if *votes == 1 { "" } else { "s" },
            voters.join(", ")
        ),
        EventPayload::ExileRecorded {
            player_name,
            votes,
            exiled,
            cleared_effects,
            ..
        } => format!(
            "{player_name} {} with {votes} in support{}",
            if *exiled {
                "was exiled"
            } else {
                "survived a call for exile"
            },
            describe_cleared(cleared_effects)
        ),
        EventPayload::PlayerExecuted {
            player_name,
            result,
            cleared_effects,
        } => {
            let suffix = match result {
                ExecutionResult::Died => "",
                ExecutionResult::Survived => " but survived",
                ExecutionResult::AppearsDead => ", registers as dead, but lives on",
            };
            format!(
                "{player_name} was executed{suffix}{}",
                describe_cleared(cleared_effects)
            )
        }
        EventPayload::DayEnded => "Nobody was executed".to_string(),
        EventPayload::InfoShown {
            step,
            players,
            shown,
        } => format!("{} saw {shown} ({step})", players.join(" and ")),
        EventPayload::GameEnded { winner } => match winner.as_str() {
            "good" => "Good wins!".to_string(),
            "evil" => "Evil wins!".to_string(),
            other => format!("Game over — {other} wins"),
        },
        EventPayload::RolesRevealed { players } => match players.as_slice() {
            [] => "The characters were hidden".to_string(),
            players => format!("Characters shown: {}", players.join(", ")),
        },
    }
}
