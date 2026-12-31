//! Immutable game state models for event sourcing.
//!
//! State refers to players by [`PlayerId`], so renames and seat changes never
//! touch anything but the player. Events and the API use names; the `*_out`
//! style accessors resolve IDs back to current names.

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::alignment::Alignment;
use crate::character::{Character, CharacterOut};
use crate::character_type::CharacterType;
use crate::events::{ClearedEffect, NextEffect};
use crate::night_step::NightStep;
use crate::player::{Death, DeathCause, PlayerOut};
use crate::script::Script;
use crate::scripts::get_script_by_name;
use crate::status_effect::{
    EffectRule, Expiry, PlayerId, ReminderOut, StatusEffect, StatusEffectOut, IS_THE_LUNATIC,
};

/// Day/night phase of the game. Nights are for character abilities (and
/// secret deaths); days are for announcements, nominations, and executions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum Phase {
    Day,
    Night,
}

/// What a resolved vote did.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum NominationOutcome {
    /// Met the execution threshold and beat the current block: the nominee is
    /// now on the block.
    OnTheBlock,
    /// Exactly tied the votes of the player on the block: nobody is on the
    /// block now (a tie means no one is executed).
    TieBlockEmptied,
    /// Not enough votes to change anything.
    BlockUnchanged,
    /// The nominee was a traveler and enough players supported their exile.
    Exiled,
    /// The nominee was a traveler and the call for exile fell short.
    ExileFailed,
}

/// What an execution did to the player.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum ExecutionResult {
    #[default]
    Died,
    /// Executed but didn't die (Devil's Advocate, Pacifist, Fool, ...).
    Survived,
    /// Registers as dead but secretly lives on (a Zombuul's first death).
    AppearsDead,
}

/// The Judge's once-per-game ruling on another player's nomination.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum JudgeRuling {
    /// The nominee goes on the block whatever the vote, and stays there.
    Pass,
    /// The nominee doesn't go on the block, whatever the vote.
    Fail,
}

/// A nomination resolved today.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct Nomination {
    /// The nominated player.
    pub player_name: String,
    /// Who nominated them, if recorded.
    pub nominator: Option<String>,
    /// Final vote count (usually `voters.len()`, but the storyteller may
    /// record a different total, e.g. a Bureaucrat's triple vote).
    pub votes: u32,
    /// Everyone who voted.
    pub voters: Vec<String>,
    pub outcome: NominationOutcome,
    /// Votes an execution needed at the time, before counting who was on the
    /// block already.
    pub threshold: u32,
}

/// A call to exile a traveler, resolved today.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct Exile {
    /// The traveler.
    pub player_name: String,
    pub supporters: Vec<String>,
    pub votes: u32,
    pub exiled: bool,
}

/// The player currently up for execution (the "chopping block").
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct ChoppingBlock {
    pub player_name: String,
    /// Vote count that put the player on the block, if the storyteller chose to
    /// record it.
    #[serde(default)]
    pub votes: Option<u32>,
}

/// [`ChoppingBlock`] as stored in the state.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BlockRecord {
    pub player: PlayerId,
    pub votes: Option<u32>,
    /// The Judge forced this execution, so no later vote can displace it.
    pub forced: bool,
}

/// [`Nomination`] as stored in the state.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NominationRecord {
    pub player: PlayerId,
    pub nominator: Option<PlayerId>,
    pub votes: u32,
    pub voters: Vec<PlayerId>,
    pub outcome: NominationOutcome,
    pub judge: Option<JudgeRuling>,
    pub threshold: u32,
    /// Everyone whose vote then would have been their one dead vote. Empty with
    /// a Voudon in play.
    pub dead_votes: Vec<PlayerId>,
}

/// How the game looks to be over. A hint for the storyteller, never a ruling.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ending {
    DemonDead,
    TwoLeft,
    SaintExecuted,
    MayorHeldOut,
    VortoxUnfed,
    TwinExecuted,
    /// Someone was executed on the day the Mastermind added.
    LastExecution {
        evil: bool,
    },
}

impl Ending {
    pub fn winner(self) -> Alignment {
        match self {
            Ending::DemonDead | Ending::MayorHeldOut | Ending::LastExecution { evil: true } => {
                Alignment::Good
            }
            Ending::TwoLeft
            | Ending::SaintExecuted
            | Ending::VortoxUnfed
            | Ending::TwinExecuted
            | Ending::LastExecution { evil: false } => Alignment::Evil,
        }
    }

    /// In a line, for the storyteller to read out.
    pub fn why(self) -> &'static str {
        match self {
            Ending::DemonDead => "The Demon is dead.",
            Ending::TwoLeft => "Only two players are left alive.",
            Ending::SaintExecuted => "The Saint was executed.",
            Ending::MayorHeldOut => "Three were left and nobody was executed, with a living Mayor.",
            Ending::VortoxUnfed => "Nobody was executed, with a Vortox in play.",
            Ending::TwinExecuted => "The good twin was executed.",
            Ending::LastExecution { evil: true } => {
                "An evil player was executed on the Mastermind’s last day."
            }
            Ending::LastExecution { evil: false } => {
                "A good player was executed on the Mastermind’s last day."
            }
        }
    }

    /// With what could keep the game going.
    fn hint(self) -> &'static str {
        match self {
            Ending::DemonDead => {
                "The demon is dead — good may have won (unless a Scarlet Woman inherits)."
            }
            Ending::TwoLeft => "Only two players live and the demon stands — evil may have won.",
            Ending::SaintExecuted => "The Saint was executed — evil may have won.",
            Ending::MayorHeldOut => {
                "Nobody was executed with three players alive and a living Mayor — good may \
                 have won (unless the Mayor is drunk or poisoned)."
            }
            Ending::VortoxUnfed => "Nobody was executed with a Vortox in play — evil may have won.",
            Ending::TwinExecuted => "The good twin was executed — evil may have won.",
            Ending::LastExecution { evil: true } => {
                "An evil player was executed on the Mastermind's extra day — good may have won."
            }
            Ending::LastExecution { evil: false } => {
                "A good player was executed on the Mastermind's extra day — evil may have won."
            }
        }
    }
}

/// [`Ending`] as sent to clients.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct GameOver {
    pub winner: Alignment,
    /// In a line, e.g. "The Demon is dead."
    pub why: String,
}

/// [`Exile`] as stored in the state.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExileRecord {
    pub player: PlayerId,
    pub supporters: Vec<PlayerId>,
    pub votes: u32,
    pub exiled: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExecutionRecord {
    pub player: PlayerId,
    pub result: ExecutionResult,
}

/// Facts about the last day and night that lapse at dawn. Kept through the
/// night because abilities ask about them (Undertaker, Flowergirl, ...).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DayRecord {
    /// Whether the day has closed, by an execution or without one.
    pub ended: bool,
    /// Executions, in order. More than one only with a Butcher in play.
    pub executions: Vec<ExecutionRecord>,
    /// The day's nominations, moved here when night begins.
    pub past_nominations: Vec<NominationRecord>,
    /// Players who died since dawn, by day or by night.
    pub deaths: Vec<PlayerId>,
    /// Characters players stopped being since dawn.
    pub former_characters: Vec<(PlayerId, String)>,
    /// Players whose death the town learned of since dawn, including those who
    /// died the night before.
    pub learned_deaths: Vec<PlayerId>,
    /// Demons who voted in a nomination, and Minions who made one. Recorded at
    /// the time, since players can change character before the abilities that
    /// ask about it.
    pub demon_voters: Vec<PlayerId>,
    pub minion_nominators: Vec<PlayerId>,
}

/// What a player was shown at night, if the storyteller recorded it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShownRecord {
    pub night: u32,
    pub step: String,
    pub players: Vec<PlayerId>,
    pub shown: String,
}

/// What dawn cleared, so stepping back into the night can restore it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BeforeDawn {
    pub day: DayRecord,
    pub expired: Vec<(PlayerId, StatusEffect)>,
}

/// Immutable snapshot of a player's state.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlayerState {
    pub id: PlayerId,
    pub name: String,
    /// The character the player holds and believes they are. The Drunk and the
    /// Lunatic are marked by reminders instead.
    pub character_name: String,
    pub alignment: String,
    /// Whether the player registers as alive to the town.
    pub is_alive: bool,
    /// The player registers as dead but is really alive (a Zombuul).
    pub secretly_alive: bool,
    /// When they first registered as dead.
    pub death: Option<Death>,
    pub has_used_dead_vote: bool,
    pub status_effects: Vec<StatusEffect>,
}

impl PlayerState {
    pub fn new(id: PlayerId, name: String, character_name: String, alignment: String) -> Self {
        PlayerState {
            id,
            name,
            character_name,
            alignment,
            is_alive: true,
            secretly_alive: false,
            death: None,
            has_used_dead_vote: false,
            status_effects: Vec::new(),
        }
    }

    /// Whether the player is really alive, whatever they register as.
    pub fn is_truly_alive(&self) -> bool {
        self.is_alive || self.secretly_alive
    }

    pub fn has_effect(&self, name: &str) -> bool {
        self.status_effects
            .iter()
            .any(|e| e.name.eq_ignore_ascii_case(name))
    }

    /// The names of the player's reminders, without repeats.
    pub fn effect_names(&self) -> Vec<String> {
        let mut names: Vec<String> = Vec::new();
        for effect in &self.status_effects {
            if !names.contains(&effect.name) {
                names.push(effect.name.clone());
            }
        }
        names
    }

    /// The character the storyteller runs the player as. A Drunk is still run
    /// as the Townsfolk they believe they are; a Lunatic is not the Demon.
    pub fn acting_character(&self) -> &str {
        if self.has_effect(IS_THE_LUNATIC) {
            "Lunatic"
        } else {
            &self.character_name
        }
    }

    /// Whether the player has no ability right now: spent, drunk, or poisoned.
    /// The Barista's "Sober & Healthy" overrides the last two.
    fn is_impaired(&self) -> bool {
        let has = |test: fn(&str) -> bool| self.status_effects.iter().any(|e| test(&e.name));
        has(|e| e == "No Ability")
            || (has(|e| e == "Poisoned" || e.starts_with("Drunk"))
                && !has(|e| e == "Sober & Healthy"))
    }

    /// What the player's vote counts for: three with the Bureaucrat's
    /// reminder, and against with the Thief's.
    fn vote_weight(&self) -> i64 {
        let size = if self.has_effect("3 Votes") { 3 } else { 1 };
        if self.has_effect("Negative Vote") {
            -size
        } else {
            size
        }
    }

    pub(crate) fn acts_as(&self, character_name: &str) -> bool {
        normalize(self.acting_character()) == normalize(character_name)
    }
}

/// Immutable snapshot of the entire game state, derived from events.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GameState {
    pub game_id: Uuid,
    pub script_name: String,
    pub included_role_names: Vec<String>,
    /// Players in seating order, clockwise.
    pub players: Vec<PlayerState>,
    /// The ID the next player to join gets.
    pub next_player_id: PlayerId,
    pub should_reveal_roles: bool,
    pub current_night_step: String,
    pub is_first_night: bool,
    /// Up to 3 character names recorded as the Demon's bluffs (good characters
    /// shown as "not in play"). Stored as names; resolved via [`Self::get_demon_bluffs`].
    pub demon_bluffs: Vec<String>,
    /// The player currently on the chopping block, if any. Cleared automatically
    /// when that player dies or is removed, or when night begins.
    pub block: Option<BlockRecord>,
    /// Whether it is currently day or night. Kept in sync with the night-step
    /// bookmark ("Dawn" = day), and driven by `DayBegan`/`NightBegan` events.
    pub phase: Phase,
    /// How many days have begun. 0 during setup and the first night.
    pub day_number: u32,
    /// Players who died during the night and haven't been announced yet.
    /// Filled by night deaths; drained by `DeathAnnounced` (or revival/removal).
    pub unannounced: Vec<PlayerId>,
    /// Nominations resolved today. Moved to `day.past_nominations` at night.
    pub nominations: Vec<NominationRecord>,
    /// Calls for exile today. Cleared when night begins.
    pub exiles: Vec<ExileRecord>,
    /// The vote count at which nominations tied, emptying the chopping block.
    /// A tie stands for the rest of the day: later nominations must beat this
    /// count, and matching it merely re-ties. Mutually exclusive with an
    /// occupied block; cleared on day/night transitions and manual block changes.
    pub tied_votes: Option<u32>,
    pub day: DayRecord,
    pub shown: Vec<ShownRecord>,
    /// Set at dawn, dropped once night falls.
    pub before_dawn: Option<BeforeDawn>,
    /// Which team won ("good"/"evil"), once the storyteller has ended the game
    /// via `POST /game/end`. `None` while the game is running.
    pub winner: Option<String>,
    /// Whose characters the projector shows, once the game is over.
    pub revealed: Vec<PlayerId>,
    pub version: i64,
    /// The latest event. Unlike `version` it is never reused after a rewind, so
    /// it identifies this exact state of the game.
    pub last_event: Uuid,
}

/// What setting the night-step bookmark does to the day cycle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StepTransition {
    /// "Dawn" from the night: a new day begins.
    NewDay,
    /// Leaving the day: a new night begins.
    NewNight,
    /// Leaving "Dawn" before anything happened: back into the same night.
    BackToNight,
    /// The phase doesn't change.
    None,
}

pub(crate) fn normalize(s: &str) -> String {
    s.trim().to_lowercase()
}

/// What `votes` do against the threshold and the count to beat, if any.
fn resolve(votes: u32, threshold: u32, standing: Option<u32>) -> NominationOutcome {
    if votes >= threshold && standing.is_none_or(|standing| votes > standing) {
        NominationOutcome::OnTheBlock
    } else if standing == Some(votes) {
        NominationOutcome::TieBlockEmptied
    } else {
        NominationOutcome::BlockUnchanged
    }
}

impl GameState {
    /// A fresh, empty game state (before `GameCreated` is applied).
    pub fn initial(game_id: Uuid, script_name: impl Into<String>) -> Self {
        GameState {
            game_id,
            script_name: script_name.into(),
            included_role_names: Vec::new(),
            players: Vec::new(),
            next_player_id: 1,
            should_reveal_roles: false,
            current_night_step: "Dusk".to_string(),
            is_first_night: true,
            demon_bluffs: Vec::new(),
            block: None,
            // Games open on the first night (setup happens before day 1).
            phase: Phase::Night,
            day_number: 0,
            unannounced: Vec::new(),
            nominations: Vec::new(),
            exiles: Vec::new(),
            tied_votes: None,
            day: DayRecord::default(),
            shown: Vec::new(),
            before_dawn: None,
            winner: None,
            revealed: Vec::new(),
            version: 0,
            last_event: Uuid::nil(),
        }
    }

    pub fn is_day(&self) -> bool {
        self.phase == Phase::Day
    }

    /// Before day 1: roles and seats are still being sorted out.
    pub fn is_setup(&self) -> bool {
        self.day_number == 0 && !self.is_day()
    }

    /// What bookmarking `step` would do to the day cycle.
    pub fn step_transition(&self, step: &str) -> StepTransition {
        match (self.is_day(), step) {
            (true, "Dawn") => StepTransition::None,
            (false, "Dawn") => StepTransition::NewDay,
            (false, _) => StepTransition::None,
            (true, "Dusk") => StepTransition::NewNight,
            (true, _) if self.day_is_untouched() => StepTransition::BackToNight,
            (true, _) => StepTransition::NewNight,
        }
    }

    /// Whether nothing has been put to the town yet today.
    fn day_is_untouched(&self) -> bool {
        self.nominations.is_empty()
            && self.exiles.is_empty()
            && self.block.is_none()
            && !self.day.ended
    }

    // --- Script lookup ---

    /// Get the [`Script`] for this game, if its name is known.
    pub fn get_script(&self) -> Option<&'static Script> {
        get_script_by_name(&self.script_name)
    }

    pub fn get_character(&self, name: &str) -> Option<&'static Character> {
        self.get_script().and_then(|s| s.get_character(name))
    }

    // --- Player lookups ---

    pub fn get_player(&self, name: &str) -> Option<&PlayerState> {
        self.players.iter().find(|p| p.name == name)
    }

    pub fn player_id(&self, name: &str) -> Option<PlayerId> {
        self.get_player(name).map(|p| p.id)
    }

    pub fn player_name(&self, id: PlayerId) -> Option<&str> {
        self.players
            .iter()
            .find(|p| p.id == id)
            .map(|p| p.name.as_str())
    }

    /// Current names for `ids`, skipping players who have left the game.
    fn names(&self, ids: &[PlayerId]) -> Vec<String> {
        ids.iter()
            .filter_map(|id| self.player_name(*id).map(str::to_string))
            .collect()
    }

    pub fn is_traveler(&self, player: &PlayerState) -> bool {
        self.get_script()
            .is_some_and(|s| s.get_traveler(&player.character_name).is_some())
    }

    /// The nearest living players counter-clockwise and clockwise of a seat
    /// (one entry if they are the same player).
    pub fn living_neighbors(&self, id: PlayerId) -> Vec<String> {
        let Some(seat) = self.players.iter().position(|p| p.id == id) else {
            return Vec::new();
        };
        let count = self.players.len();
        let nearest = |step: usize| {
            (1..count)
                .map(|i| &self.players[(seat + i * step) % count])
                .find(|p| p.is_alive)
                .map(|p| p.name.clone())
        };
        // Stepping by `count - 1` walks the circle counter-clockwise.
        let mut neighbors: Vec<String> = nearest(count - 1).into_iter().collect();
        neighbors.extend(nearest(1));
        neighbors.dedup();
        neighbors
    }

    // --- Names for the API ---

    pub fn chopping_block(&self) -> Option<ChoppingBlock> {
        let block = self.block.as_ref()?;
        Some(ChoppingBlock {
            player_name: self.player_name(block.player)?.to_string(),
            votes: block.votes,
        })
    }

    pub fn deaths_to_announce(&self) -> Vec<String> {
        self.names(&self.unannounced)
    }

    pub fn nominations_today(&self) -> Vec<Nomination> {
        self.nominations_out(&self.nominations)
    }

    /// The nominations of the day that just ended, during the night after it.
    pub fn last_day_nominations(&self) -> Vec<Nomination> {
        self.nominations_out(&self.day.past_nominations)
    }

    fn nominations_out(&self, records: &[NominationRecord]) -> Vec<Nomination> {
        records
            .iter()
            .filter_map(|n| {
                Some(Nomination {
                    player_name: self.player_name(n.player)?.to_string(),
                    nominator: n
                        .nominator
                        .and_then(|id| self.player_name(id))
                        .map(str::to_string),
                    votes: n.votes,
                    voters: self.names(&n.voters),
                    outcome: n.outcome,
                    threshold: n.threshold,
                })
            })
            .collect()
    }

    /// Whose characters the projector shows.
    pub fn revealed_players(&self) -> Vec<String> {
        self.names(&self.revealed)
    }

    pub fn exiles_today(&self) -> Vec<Exile> {
        self.exiles
            .iter()
            .filter_map(|e| {
                Some(Exile {
                    player_name: self.player_name(e.player)?.to_string(),
                    supporters: self.names(&e.supporters),
                    votes: e.votes,
                    exiled: e.exiled,
                })
            })
            .collect()
    }

    /// The player executed today or, at night, during the day that just ended.
    pub fn executed_today(&self) -> Option<String> {
        self.day
            .executions
            .last()
            .and_then(|e| self.player_name(e.player))
            .map(str::to_string)
    }

    pub fn player_out(&self, player: &PlayerState) -> PlayerOut {
        let alignment = Alignment::from_str(&player.alignment).unwrap_or(Alignment::Unknown);
        let character = self
            .get_script()
            .and_then(|s| s.get_any(&player.character_name))
            .map(Character::to_out)
            // Invariant: a player's character is always in the script. Fall back
            // to a minimal model rather than panicking inside a request handler.
            .unwrap_or_else(|| CharacterOut {
                name: player.character_name.clone(),
                description: String::new(),
                icon_path: format!(
                    "{}.png",
                    player.character_name.to_lowercase().replace(' ', "")
                ),
                alignment,
                category: CharacterType::Townsfolk,
            });
        PlayerOut {
            id: player.id,
            seat: self
                .players
                .iter()
                .position(|p| p.id == player.id)
                .map_or(0, |i| i + 1),
            name: player.name.clone(),
            character,
            alignment,
            true_character: self
                .true_character(player)
                .map_or_else(|| player.character_name.clone(), |c| c.name.clone()),
            impairments: self.impairments(player),
            is_alive: player.is_alive,
            secretly_alive: player.secretly_alive,
            death: player.death,
            has_used_dead_vote: player.has_used_dead_vote,
            living_neighbors: self.living_neighbors(player.id),
            status_effects: player.effect_names(),
            reminders: player
                .status_effects
                .iter()
                .map(|e| ReminderOut {
                    name: e.name.clone(),
                    source: e
                        .source
                        .and_then(|id| self.player_name(id))
                        .map(str::to_string),
                    expires: e.expires,
                })
                .collect(),
        }
    }

    /// Whether `name` made one of today's nominations.
    pub fn has_nominated_today(&self, name: &str) -> bool {
        let id = self.player_id(name);
        id.is_some() && self.nominations.iter().any(|n| n.nominator == id)
    }

    // --- Derived vote info ---

    /// Players who register as alive.
    pub fn living_player_count(&self) -> usize {
        self.players.iter().filter(|p| p.is_alive).count()
    }

    /// The living player using this public ability (a traveler's voting rule),
    /// unless they are drunk, poisoned, or have spent it.
    fn active(&self, character_name: &str) -> Option<&PlayerState> {
        self.players
            .iter()
            .find(|p| p.is_alive && p.acts_as(character_name) && !p.is_impaired())
    }

    /// Whether a Voudon is in play: only they and the dead vote, dead votes
    /// aren't spent, and no majority is needed.
    pub fn voudon_votes(&self) -> bool {
        self.active("Voudon").is_some()
    }

    /// Whether a Bishop is in play: only the Storyteller nominates.
    pub fn storyteller_nominates(&self) -> bool {
        self.active("Bishop").is_some()
    }

    /// The Judge, while they can still force a result.
    pub fn available_judge(&self) -> Option<&PlayerState> {
        self.active("Judge")
    }

    /// Something the storyteller still has to do before nominations close.
    pub fn storyteller_note(&self) -> Option<String> {
        let bishop = self.active("Bishop")?;
        if !self.is_day() || self.day.ended {
            return None;
        }
        let opposing = match bishop.alignment.as_str() {
            "good" => "evil",
            "evil" => "good",
            _ => return Some("Set the Bishop's alignment to track who must be nominated.".into()),
        };
        let nominated = self.nominations.iter().any(|n| {
            self.players
                .iter()
                .any(|p| p.id == n.player && p.alignment == opposing)
        });
        (!nominated).then(|| {
            format!(
                "The Bishop is {opposing_of}, so nominate at least one {opposing} player today.",
                opposing_of = bishop.alignment
            )
        })
    }

    /// Votes needed to execute: >= 50% of living players, rounded up, or a
    /// single vote with a Voudon in play.
    pub fn execution_threshold(&self) -> usize {
        if self.voudon_votes() {
            return 1;
        }
        self.living_player_count().div_ceil(2)
    }

    /// Support needed to exile a traveler (>= 50% of all players, dead or alive).
    pub fn exile_threshold(&self) -> usize {
        self.players.len().div_ceil(2)
    }

    pub fn get_dead_players_with_vote(&self) -> Vec<String> {
        self.players
            .iter()
            .filter(|p| !p.is_alive && !p.has_used_dead_vote)
            .map(|p| p.name.clone())
            .collect()
    }

    /// Everyone currently allowed to vote: living players, plus dead players
    /// who still hold their one dead vote. With a Voudon in play, the Voudon
    /// and all the dead.
    pub fn eligible_voters(&self) -> Vec<String> {
        let voudon = self.active("Voudon").map(|p| p.id);
        self.players
            .iter()
            .filter(|p| match voudon {
                Some(id) => !p.is_alive || p.id == id,
                None => p.is_alive || !p.has_used_dead_vote,
            })
            .map(|p| p.name.clone())
            .collect()
    }

    /// Count the votes of `voters`, with the Bureaucrat's and Thief's reminders
    /// applied. Abilities don't affect support for an exile.
    pub fn count_votes(&self, voters: &[String], is_exile: bool) -> u32 {
        if is_exile {
            return voters.len() as u32;
        }
        let total: i64 = voters
            .iter()
            .filter_map(|name| self.get_player(name))
            .map(PlayerState::vote_weight)
            .sum();
        total.max(0) as u32
    }

    /// Whether a player has already been nominated today (each player may be
    /// nominated at most once per day).
    pub fn was_nominated_today(&self, name: &str) -> bool {
        self.player_id(name)
            .is_some_and(|id| self.nominations.iter().any(|n| n.player == id))
    }

    /// Whether a living Butcher may still nominate after today's execution.
    fn butcher_may_nominate(&self) -> bool {
        self.day.executions.len() == 1 && self.active("Butcher").is_some()
    }

    /// Whether the Judge forced the execution of whoever is on the block.
    pub fn execution_forced(&self) -> bool {
        self.block.as_ref().is_some_and(|b| b.forced)
    }

    /// Whether nominations are over for today.
    pub fn nominations_closed(&self) -> bool {
        self.execution_forced() || (self.day.ended && !self.butcher_may_nominate())
    }

    /// Everyone who may still nominate today: living players who haven't.
    pub fn eligible_nominators(&self) -> Vec<String> {
        if !self.is_day() || self.nominations_closed() || self.storyteller_nominates() {
            return Vec::new();
        }
        self.players
            .iter()
            .filter(|p| {
                if self.day.ended {
                    return p.is_alive && p.acts_as("Butcher");
                }
                p.is_alive && !self.nominations.iter().any(|n| n.nominator == Some(p.id))
            })
            .map(|p| p.name.clone())
            .collect()
    }

    /// Votes a new nomination needs to put its nominee on the block: the base
    /// execution threshold, raised to one more than the standing count — the
    /// current block's votes, or the count earlier nominations tied at.
    pub fn votes_to_take_block(&self) -> u32 {
        let threshold = self.execution_threshold() as u32;
        match self.standing_votes() {
            Some(votes) => threshold.max(votes + 1),
            None => threshold,
        }
    }

    /// The count a new nomination has to beat, if any.
    fn standing_votes(&self) -> Option<u32> {
        self.block
            .as_ref()
            .and_then(|b| b.votes)
            .or(self.tied_votes)
    }

    /// Decide what a vote count does to the chopping block.
    ///
    /// Meeting the execution threshold AND beating the standing count takes
    /// the block; exactly matching it (block holder or standing tie alike)
    /// means nobody is on the block and the tie persists; anything less changes
    /// nothing. A block whose vote count was never recorded (set manually
    /// without votes) is replaced by any threshold-meeting vote and can't be
    /// tied.
    pub fn resolve_votes(&self, votes: u32) -> NominationOutcome {
        // With no count recorded there is nothing standing to beat or match.
        resolve(
            votes,
            self.execution_threshold() as u32,
            self.standing_votes(),
        )
    }

    /// What today's nominations come to with `votes` for `player`'s: the
    /// outcome of each, in order.
    pub fn outcomes_with(&self, player: PlayerId, votes: u32) -> Vec<NominationOutcome> {
        let mut standing = None;
        let outcomes = self.nominations.iter().map(|n| {
            let votes = if n.player == player { votes } else { n.votes };
            let outcome = match n.judge {
                Some(JudgeRuling::Pass) => NominationOutcome::OnTheBlock,
                Some(JudgeRuling::Fail) => NominationOutcome::BlockUnchanged,
                None => resolve(votes, n.threshold, standing),
            };
            if outcome != NominationOutcome::BlockUnchanged {
                standing = Some(votes);
            }
            outcome
        });
        outcomes.collect()
    }

    /// Everyone who had a vote in one of today's nominations, to correct it.
    pub fn could_vote_in(&self, nomination: &NominationRecord) -> Vec<String> {
        let now = self.eligible_voters();
        let could = self.players.iter().filter(|p| {
            let alive_then = !self.voudon_votes() && !nomination.dead_votes.contains(&p.id);
            nomination.voters.contains(&p.id) || alive_then || now.contains(&p.name)
        });
        could.map(|p| p.name.clone()).collect()
    }

    /// How the game looks to be over, if it does. Stays once a winner is recorded.
    pub fn ending(&self) -> Option<Ending> {
        let demons: Vec<&PlayerState> = self
            .players
            .iter()
            .filter(|p| {
                self.get_character(p.acting_character())
                    .is_some_and(|c| c.category == CharacterType::Demon)
            })
            .collect();
        if demons.is_empty() {
            return None; // no demon in play (yet)
        }
        let saint_executed = self.day.executions.iter().any(|e| {
            let player = self.players.iter().find(|p| p.id == e.player);
            // One who was dead already keeps the death they had.
            let died = |p: &PlayerState| p.death.is_some_and(|d| d.cause == DeathCause::Executed);
            e.result == ExecutionResult::Died
                && player.is_some_and(|p| p.acts_as("Saint") && died(p) && self.is_able(p))
        });
        if saint_executed {
            return Some(Ending::SaintExecuted);
        }
        let twins = self.twins();
        if let Some((_, good)) = twins {
            if self.day.executions.iter().any(|e| e.player == good.id) {
                return Some(Ending::TwinExecuted);
            }
        }
        let good_can_win = !twins.is_some_and(|(evil, good)| evil.is_alive && good.is_alive);
        if demons.iter().all(|p| !p.is_truly_alive()) {
            return self.after_the_demon(&demons).filter(|_| good_can_win);
        }
        let living_non_travelers = self
            .players
            .iter()
            .filter(|p| p.is_truly_alive() && !self.is_traveler(p))
            .count();
        if living_non_travelers <= 2 {
            return Some(Ending::TwoLeft);
        }
        if self.day.ended && self.day.executions.is_empty() {
            if demons
                .iter()
                .any(|p| p.is_truly_alive() && p.acts_as("Vortox") && self.is_able(p))
            {
                return Some(Ending::VortoxUnfed);
            }
            let mayor = self.living_and_able("Mayor").is_some();
            if mayor && good_can_win && self.living_player_count() == 3 {
                return Some(Ending::MayorHeldOut);
            }
        }
        None
    }

    /// The living player whose ability as this character works now.
    fn living_and_able(&self, character_name: &str) -> Option<&PlayerState> {
        let mut players = self.players.iter();
        players.find(|p| p.is_alive && p.acts_as(character_name) && self.is_able(p))
    }

    /// The evil and the good twin, while the Evil Twin's ability works.
    fn twins(&self) -> Option<(&PlayerState, &PlayerState)> {
        let holder = self.living_and_able("Evil Twin")?;
        let other = self.players.iter().find(|p| {
            let mut effects = p.status_effects.iter();
            effects.any(|e| e.name == "Twin" && e.source == Some(holder.id))
        })?;
        match (holder.alignment.as_str(), other.alignment.as_str()) {
            ("evil", "good") => Some((holder, other)),
            ("good", "evil") => Some((other, holder)),
            _ => None,
        }
    }

    /// Every Demon is dead. Good wins, unless one was executed with a Mastermind
    /// in play: then there is one more day, and an execution decides it.
    fn after_the_demon(&self, demons: &[&PlayerState]) -> Option<Ending> {
        let executed = demons
            .iter()
            .filter_map(|p| p.death)
            .filter(|death| death.cause == DeathCause::Executed)
            .map(|death| death.number)
            .max();
        let (Some(day), Some(_)) = (executed, self.living_and_able("Mastermind")) else {
            return Some(Ending::DemonDead);
        };
        if self.day_number <= day {
            return None;
        }
        if self.day_number > day + 1 {
            return Some(Ending::DemonDead);
        }
        let last = self.day.executions.first();
        let last = last.and_then(|e| self.players.iter().find(|p| p.id == e.player));
        match last {
            Some(player) => Some(Ending::LastExecution {
                evil: player.alignment == "evil",
            }),
            None => self.day.ended.then_some(Ending::DemonDead),
        }
    }

    /// The same for clients: who would win, and why.
    pub fn game_over(&self) -> Option<GameOver> {
        self.ending().map(|ending| GameOver {
            winner: ending.winner(),
            why: ending.why().to_string(),
        })
    }

    /// A heads-up that the game may be over. The storyteller confirms with
    /// `POST /game/end` — abilities like the Scarlet Woman can keep a game
    /// going, so this is a hint, never a ruling.
    pub fn game_over_hint(&self) -> Option<String> {
        let open = self.ending().filter(|_| self.winner.is_none());
        open.map(|ending| ending.hint().to_string())
    }

    // --- Night steps ---

    pub fn get_night_steps(&self) -> Vec<&'static NightStep> {
        let Some(script) = self.get_script() else {
            return Vec::new();
        };
        let steps = if self.is_first_night {
            &script.first_night_steps
        } else {
            &script.other_night_steps
        };
        steps
            .iter()
            .filter(|step| {
                step.always_show
                    || !self.step_holders(step).is_empty()
                    || (step.show_when_changed
                        && (self.day.former_characters.iter()).any(|(_, c)| c == &step.name))
            })
            .collect()
    }

    /// The players whose character this step is for.
    pub(crate) fn step_holders(&self, step: &NightStep) -> Vec<&PlayerState> {
        self.players
            .iter()
            .filter(|p| {
                p.acts_as(&step.name)
                    && (p.is_truly_alive()
                        // A dead Minion that kept its ability (Vigormortis).
                        || p.has_effect("Has Ability")
                        || (step.show_when_dead
                            && (self.day.deaths.contains(&p.id)
                                // Acts the night after learning of their death.
                                || (p.acts_as("Moonchild")
                                    && self.day.learned_deaths.contains(&p.id)))))
            })
            .collect()
    }

    // --- Status effects ---

    /// Every reminder the characters in play can introduce, plus those for
    /// characters whose player doesn't know they are it.
    pub fn get_status_effects(&self) -> Vec<StatusEffectOut> {
        let Some(script) = self.get_script() else {
            return Vec::new();
        };
        let mut effects: Vec<StatusEffectOut> = Vec::new();
        for character in &script.characters {
            for effect in &character.global_status_effects {
                effects.push(StatusEffectOut {
                    name: effect.clone(),
                    character_name: character.name.clone(),
                });
            }
        }
        for player in &self.players {
            if let Some(character) = script.get_any(&player.character_name) {
                effects.extend(character.get_status_effects_out());
            }
        }
        effects.sort_by(|a, b| a.character_name.cmp(&b.character_name));
        effects
    }

    fn effect_rule(&self, source: &PlayerState, effect: &str) -> EffectRule {
        let Some(script) = self.get_script() else {
            return EffectRule::default();
        };
        let introduces = |c: &&Character| c.status_effects.iter().any(|e| e == effect);
        // A Philosopher keeps up what they did before they became another.
        let before = source.has_effect("Is the Philosopher");
        let before = before.then(|| script.get_any("Philosopher")).flatten();
        script
            .get_any(&source.character_name)
            .filter(introduces)
            // The Lunatic holds the Demon they believe they are.
            .or_else(|| script.get_any(source.acting_character()).filter(introduces))
            .or(before)
            .map(|c| c.effect_rule(effect))
            .unwrap_or_default()
    }

    /// When a reminder from `source` runs out, per the game data.
    pub fn default_expiry(&self, source: &str, effect: &str) -> Option<Expiry> {
        self.get_player(source)
            .and_then(|p| self.effect_rule(p, effect).expires)
    }

    /// The players whose character introduces a reminder.
    fn possible_sources(&self, effect: &str) -> Vec<&PlayerState> {
        let Some(script) = self.get_script() else {
            return Vec::new();
        };
        let introduces = |p: &&PlayerState| {
            script
                .get_any(&p.character_name)
                .is_some_and(|c| c.status_effects.iter().any(|e| e == effect))
        };
        self.players.iter().filter(introduces).collect()
    }

    /// When a reminder runs out that any of several players may have caused, if
    /// it is the same for all of them.
    pub fn agreed_expiry(&self, effect: &str) -> Option<Expiry> {
        let sources = self.possible_sources(effect).into_iter();
        let mut expiries = sources.map(|p| self.effect_rule(p, effect).expires);
        let first = expiries.next()??;
        expiries.all(|other| other == Some(first)).then_some(first)
    }

    /// Work out which player's ability a reminder comes from: the one player
    /// whose character introduces it. Ambiguous reminders have no source.
    pub fn infer_effect_source(&self, target: &str, effect: &str) -> Option<String> {
        let candidates = self.possible_sources(effect);
        // "No Ability" marks the holder's own spent ability.
        if effect == "No Ability" {
            return candidates
                .iter()
                .find(|p| p.name == target)
                .map(|p| p.name.clone());
        }
        match candidates.as_slice() {
            [only] => Some(only.name.clone()),
            _ => None,
        }
    }

    fn collect_effects(
        &self,
        ends: impl Fn(&PlayerState, &StatusEffect) -> bool,
    ) -> Vec<ClearedEffect> {
        self.players
            .iter()
            .flat_map(|p| {
                p.status_effects
                    .iter()
                    .filter(|e| ends(p, e))
                    .map(|e| ClearedEffect {
                        becomes: None,
                        player_name: p.name.clone(),
                        effect: e.name.clone(),
                        source: e
                            .source
                            .and_then(|id| self.player_name(id))
                            .map(str::to_string),
                    })
                    .collect::<Vec<_>>()
            })
            .collect()
    }

    /// Reminders that run out at `when`, and what takes the place of those that
    /// last longer. One given a different expiry by hand simply ends.
    pub fn expiring_effects(&self, when: Expiry) -> Vec<ClearedEffect> {
        let mut expiring = self.collect_effects(|_, e| e.expires == Some(when));
        for c in &mut expiring {
            let Some(source) = c.source.as_ref().and_then(|s| self.get_player(s)) else {
                continue;
            };
            let rule = self.effect_rule(source, &c.effect);
            c.becomes = rule
                .becomes
                .filter(|_| rule.expires == Some(when))
                .map(|effect| NextEffect {
                    expires: self.effect_rule(source, &effect).expires,
                    effect,
                });
        }
        expiring
    }

    /// Reminders that run out if the bookmark moves to `step`.
    pub fn effects_expiring_at_step(&self, step: &str) -> Vec<ClearedEffect> {
        match self.step_transition(step) {
            StepTransition::NewDay => self.expiring_effects(Expiry::Dawn),
            StepTransition::NewNight => self.expiring_effects(Expiry::Dusk),
            StepTransition::BackToNight | StepTransition::None => Vec::new(),
        }
    }

    /// Reminders that end because `player_name` lost their ability by dying.
    pub fn effects_ended_by_death(&self, player_name: &str) -> Vec<ClearedEffect> {
        let Some(player) = self.get_player(player_name) else {
            return Vec::new();
        };
        // The Vigormortis lets a Minion it kills keep their ability.
        if player.has_effect("Has Ability") {
            return Vec::new();
        }
        self.effects_ended_by_ability(player_name)
    }

    /// Reminders that end with the ability of `player_name`.
    fn effects_ended_by_ability(&self, player_name: &str) -> Vec<ClearedEffect> {
        let Some(player) = self.get_player(player_name) else {
            return Vec::new();
        };
        self.collect_effects(|_, e| {
            // Reminders without a source are matched on the character alone.
            e.source.is_none_or(|id| id == player.id)
                && self.effect_rule(player, &e.name).ends_with_source
        })
    }

    /// Reminders that end because `player_name` becomes a new character: those
    /// their old ability kept up, and their own spent-ability marker.
    pub fn effects_ended_by_change(&self, player_name: &str) -> Vec<ClearedEffect> {
        let mut cleared = self.effects_ended_by_ability(player_name);
        cleared.extend(self.collect_effects(|p, e| {
            p.name == player_name && e.name == "No Ability" && e.source.is_none_or(|id| id == p.id)
        }));
        cleared
    }

    // --- Unclaimed travelers ---

    pub fn get_unclaimed_travelers(&self) -> Vec<&'static Character> {
        let Some(script) = self.get_script() else {
            return Vec::new();
        };
        let claimed: Vec<&str> = self
            .players
            .iter()
            .map(|p| p.character_name.as_str())
            .collect();
        script
            .travelers
            .iter()
            .filter(|t| !claimed.contains(&t.name.as_str()))
            .collect()
    }

    // --- Included roles as Character objects ---

    pub fn get_included_roles(&self) -> Vec<&'static Character> {
        self.resolve_characters(&self.included_role_names)
    }

    // --- Demon bluffs ---

    /// The recorded demon bluffs as [`Character`] objects, resolved against the
    /// script. Names that don't resolve (e.g. unknown script) are dropped.
    pub fn get_demon_bluffs(&self) -> Vec<&'static Character> {
        self.resolve_characters(&self.demon_bluffs)
    }

    fn resolve_characters(&self, names: &[String]) -> Vec<&'static Character> {
        names
            .iter()
            .filter_map(|name| self.get_character(name))
            .collect()
    }
}

/// Convert included role names to [`CharacterOut`] API models.
pub fn game_state_to_included_role_outs(state: &GameState) -> Vec<CharacterOut> {
    state
        .get_included_roles()
        .iter()
        .map(|c| c.to_out())
        .collect()
}
