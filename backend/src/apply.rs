//! Pure functions to apply events to game state.
//!
//! Events name players as they were called at the time; names are resolved to
//! IDs against the state each event applies to.

use crate::character_type::CharacterType;
use crate::error::GameError;
use crate::events::{ClearedEffect, EventPayload, GameEvent};
use crate::game_state::{
    normalize, BeforeDawn, BlockRecord, ExecutionRecord, ExecutionResult, ExileRecord, GameState,
    JudgeRuling, NominationOutcome, NominationRecord, Phase, PlayerState, ShownRecord,
    StepTransition,
};
use crate::player::{Death, DeathCause};
use crate::status_effect::{PlayerId, StatusEffect, IS_THE_LUNATIC};

/// Remove the first role matching `name` (case-insensitive) from `roles`.
fn remove_first_role(roles: &mut Vec<String>, name: &str) -> bool {
    let normalized = normalize(name);
    let found = roles.iter().position(|r| normalize(r) == normalized);
    if let Some(idx) = found {
        roles.remove(idx);
    }
    found.is_some()
}

/// Apply a single event to produce a new game state. Pure function. Events
/// naming unknown players are no-ops, so replay never fails.
pub fn apply(state: &GameState, event: &GameEvent) -> GameState {
    let mut next = state.clone();
    match &event.payload {
        EventPayload::GameCreated { script_name } => {
            next = GameState::initial(event.game_id, script_name.clone());
        }

        EventPayload::NightStepSet {
            step,
            cleared_effects,
        } => {
            next.current_night_step = step.clone();
            // The phase follows the bookmark ("Dawn" is the day marker), so
            // clients driving raw steps get the same day cycle as
            // `DayBegan`/`NightBegan`.
            match state.step_transition(step) {
                StepTransition::NewDay => next.enter_day(cleared_effects),
                StepTransition::NewNight => {
                    next.is_first_night = false;
                    next.enter_night(cleared_effects);
                }
                StepTransition::BackToNight => next.resume_night(),
                StepTransition::None => {
                    if !next.is_day() {
                        next.clear_block();
                    }
                }
            }
        }

        EventPayload::FirstNightSet {
            is_first_night,
            cleared_effects,
        } => {
            next.is_first_night = *is_first_night;
            next.current_night_step = "Dusk".to_string();
            next.enter_night(cleared_effects);
        }

        EventPayload::RoleVisibilitySet {
            should_reveal_roles,
        } => next.should_reveal_roles = *should_reveal_roles,

        EventPayload::RoleIncluded { name } => next.included_role_names.push(name.clone()),

        EventPayload::RolesIncluded { names } => {
            next.included_role_names.extend(names.iter().cloned());
        }

        EventPayload::RoleRemoved { name } => {
            remove_first_role(&mut next.included_role_names, name);
        }

        EventPayload::PlayerAdded {
            player_name,
            character_name,
            alignment,
        } => {
            // Remove the assigned character from the pool.
            remove_first_role(&mut next.included_role_names, character_name);
            next.seat_player(player_name, character_name, alignment);
        }

        EventPayload::TravelerAdded {
            player_name,
            traveler_name,
            alignment,
        } => next.seat_player(player_name, traveler_name, alignment),

        EventPayload::PlayerRemoved { player_name } => {
            if let Some(idx) = next.players.iter().position(|p| &p.name == player_name) {
                // Travelers are chosen directly, never drawn from the pool, so
                // they don't go back into it either.
                let returns_to_pool = !state.is_traveler(&state.players[idx]);
                let removed = next.players.remove(idx);
                if returns_to_pool {
                    next.included_role_names.push(removed.character_name);
                }
                next.forget_player(removed.id);
            }
        }

        EventPayload::PlayerRenamed { old_name, new_name } => {
            next.update_player(old_name, |p| p.name = new_name.clone());
        }

        EventPayload::CharactersSwapped {
            name1,
            name2,
            swap_alignments,
        } => {
            if let (Some(p1), Some(p2)) = (state.get_player(name1), state.get_player(name2)) {
                for (target, from) in [(name1, p2), (name2, p1)] {
                    next.update_player(target, |p| {
                        p.character_name = from.character_name.clone();
                        if *swap_alignments {
                            p.alignment = from.alignment.clone();
                        }
                    });
                }
            }
        }

        EventPayload::CharacterChanged {
            player_name,
            character_name,
            alignment,
            cleared_effects,
        } => {
            next.clear_effects(cleared_effects);
            if let Some(player) = state.get_player(player_name) {
                if state.is_setup() {
                    // Still dealing: trade the old character for one in the pool.
                    if remove_first_role(&mut next.included_role_names, character_name) {
                        next.included_role_names.push(player.character_name.clone());
                    }
                } else {
                    next.day
                        .former_characters
                        .push((player.id, player.character_name.clone()));
                }
            }
            next.update_player(player_name, |p| {
                p.character_name = character_name.clone();
                p.alignment = alignment.clone();
            });
        }

        EventPayload::PlayersReordered { names } => {
            // Stable, so anyone missing from the list keeps their place after it.
            next.players.sort_by_key(|p| {
                names
                    .iter()
                    .position(|n| n == &p.name)
                    .unwrap_or(names.len())
            });
        }

        EventPayload::PlayerAliveSet {
            player_name,
            is_alive,
            secretly_alive,
            cleared_effects,
        } => {
            if *is_alive {
                next.update_player(player_name, |p| {
                    p.is_alive = true;
                    p.secretly_alive = false;
                    p.death = None;
                });
                if let Some(id) = state.player_id(player_name) {
                    // A revived player has no death to announce.
                    next.unannounced.retain(|p| *p != id);
                    next.day.deaths.retain(|p| *p != id);
                }
            } else {
                next.kill(player_name, *secretly_alive, None);
            }
            next.clear_effects(cleared_effects);
        }

        EventPayload::DeadVoteUsedSet {
            player_name,
            has_used_dead_vote,
        } => next.update_player(player_name, |p| p.has_used_dead_vote = *has_used_dead_vote),

        EventPayload::PlayerAlignmentSet {
            player_name,
            alignment,
        } => next.update_player(player_name, |p| p.alignment = alignment.clone()),

        EventPayload::StatusEffectAdded {
            player_name,
            effect,
            source,
            expires,
        } => {
            let source = source.as_ref().and_then(|s| state.player_id(s));
            next.update_player(player_name, |p| {
                // The Lunatic holds an evil character but is good.
                if effect.eq_ignore_ascii_case(IS_THE_LUNATIC) {
                    p.alignment = "good".to_string();
                }
                match p
                    .status_effects
                    .iter_mut()
                    .find(|e| &e.name == effect && e.source == source)
                {
                    Some(existing) => existing.expires = *expires,
                    None => p.status_effects.push(StatusEffect {
                        name: effect.clone(),
                        source,
                        expires: *expires,
                    }),
                }
            });
        }

        EventPayload::StatusEffectRemoved {
            player_name,
            effect,
            source,
        } => {
            let source_id = source.as_ref().and_then(|s| state.player_id(s));
            next.update_player(player_name, |p| {
                p.status_effects
                    .retain(|e| &e.name != effect || (source.is_some() && e.source != source_id));
            });
        }

        EventPayload::DemonBluffsSet { bluffs } => next.demon_bluffs = bluffs.clone(),

        EventPayload::ChoppingBlockSet { player_name, votes } => {
            next.block = state.player_id(player_name).map(|player| BlockRecord {
                player,
                votes: *votes,
                forced: false,
            });
            // Manual override: the storyteller's block replaces any standing tie.
            next.tied_votes = None;
        }

        EventPayload::ChoppingBlockCleared => next.clear_block(),

        EventPayload::DayBegan { cleared_effects } => {
            next.current_night_step = "Dawn".to_string();
            next.enter_day(cleared_effects);
        }

        EventPayload::NightBegan { cleared_effects } => {
            next.current_night_step = "Dusk".to_string();
            // The first night is the one the game starts in; a night begun
            // after any day is a later night.
            next.is_first_night = next.day_number == 0;
            next.enter_night(cleared_effects);
        }

        EventPayload::DeathAnnounced { player_name } => {
            if let Some(id) = state.player_id(player_name) {
                next.unannounced.retain(|p| *p != id);
            }
        }

        EventPayload::NominationRecorded {
            player_name,
            voters,
            votes,
            nominator,
            outcome,
            judge,
        } => {
            // Older logs don't carry the outcome; work it out.
            let outcome = outcome.unwrap_or_else(|| state.resolve_votes(*votes));
            // Dead voters spend their one dead vote, unless a Voudon lets them
            // vote without it.
            if !state.voudon_votes() {
                for voter in voters {
                    next.update_player(voter, |p| {
                        if !p.is_alive {
                            p.has_used_dead_vote = true;
                        }
                    });
                }
            }
            if let (Some(_), Some(judge)) = (judge, state.available_judge()) {
                next.update_player(&judge.name, |p| {
                    p.status_effects.push(StatusEffect {
                        name: "No Ability".to_string(),
                        source: Some(judge.id),
                        expires: None,
                    });
                });
            }
            if let Some(player) = state.player_id(player_name) {
                match outcome {
                    NominationOutcome::OnTheBlock => {
                        next.block = Some(BlockRecord {
                            player,
                            votes: Some(*votes),
                            forced: *judge == Some(JudgeRuling::Pass),
                        });
                        next.tied_votes = None;
                    }
                    NominationOutcome::TieBlockEmptied => {
                        next.block = None;
                        next.tied_votes = Some(*votes);
                    }
                    NominationOutcome::BlockUnchanged
                    | NominationOutcome::Exiled
                    | NominationOutcome::ExileFailed => {}
                }
                next.day.demon_voters.extend(
                    ids(state, voters)
                        .into_iter()
                        .filter(|id| state.is_true_category(*id, CharacterType::Demon)),
                );
                next.day.minion_nominators.extend(
                    nominator
                        .as_ref()
                        .and_then(|n| state.player_id(n))
                        .filter(|id| state.is_true_category(*id, CharacterType::Minion)),
                );
                let dead_votes = if state.voudon_votes() {
                    Vec::new()
                } else {
                    let dead = state.players.iter().filter(|p| !p.is_alive);
                    dead.map(|p| p.id).collect()
                };
                next.nominations.push(NominationRecord {
                    judge: *judge,
                    threshold: state.execution_threshold() as u32,
                    dead_votes,
                    player,
                    nominator: nominator.as_ref().and_then(|n| state.player_id(n)),
                    votes: *votes,
                    voters: ids(state, voters),
                    outcome,
                });
            }
        }

        EventPayload::NominationCorrected {
            player_name,
            voters,
            votes,
            outcomes,
        } => {
            let player = state.player_id(player_name);
            if let Some(at) = state
                .nominations
                .iter()
                .position(|n| Some(n.player) == player)
            {
                next.correct_nomination(at, ids(state, voters), *votes, outcomes);
            }
        }

        EventPayload::ExileRecorded {
            player_name,
            supporters,
            votes,
            exiled,
            cleared_effects,
            ..
        } => {
            if let Some(player) = state.player_id(player_name) {
                next.exiles.push(ExileRecord {
                    player,
                    supporters: ids(state, supporters),
                    votes: *votes,
                    exiled: *exiled,
                });
                if *exiled {
                    next.kill(player_name, false, Some(DeathCause::Exiled));
                }
            }
            next.clear_effects(cleared_effects);
        }

        EventPayload::PlayerExecuted {
            player_name,
            result,
            cleared_effects,
        } => {
            if let Some(player) = state.player_id(player_name) {
                next.day.executions.push(ExecutionRecord {
                    player,
                    result: *result,
                });
            }
            next.day.ended = true;
            // The block resolves whether or not the player died.
            next.clear_block();
            match result {
                ExecutionResult::Died => next.kill(player_name, false, Some(DeathCause::Executed)),
                ExecutionResult::AppearsDead => {
                    next.kill(player_name, true, Some(DeathCause::Executed))
                }
                ExecutionResult::Survived => {}
            }
            next.clear_effects(cleared_effects);
        }

        EventPayload::DayEnded => {
            next.day.ended = true;
            next.clear_block();
        }

        EventPayload::InfoShown {
            step,
            players,
            shown,
        } => next.shown.push(ShownRecord {
            night: state.night_number(),
            step: step.clone(),
            players: ids(state, players),
            shown: shown.clone(),
        }),

        EventPayload::GameEnded { winner } => next.winner = Some(winner.clone()),

        EventPayload::RolesRevealed { players } => next.revealed = ids(state, players),
    }
    next.version = state.version + 1;
    next.last_event = event.id;
    next
}

fn ids(state: &GameState, names: &[String]) -> Vec<PlayerId> {
    names.iter().filter_map(|n| state.player_id(n)).collect()
}

/// In-place updates used while building the next state.
impl GameState {
    fn update_player(&mut self, name: &str, update: impl FnOnce(&mut PlayerState)) {
        if let Some(player) = self.players.iter_mut().find(|p| p.name == name) {
            update(player);
        }
    }

    fn seat_player(&mut self, name: &str, character: &str, alignment: &str) {
        self.players.push(PlayerState::new(
            self.next_player_id,
            name.to_string(),
            character.to_string(),
            alignment.to_string(),
        ));
        self.next_player_id += 1;
    }

    fn forget_player(&mut self, id: PlayerId) {
        if self.block.as_ref().is_some_and(|b| b.player == id) {
            self.block = None;
        }
        self.unannounced.retain(|p| *p != id);
        self.day.deaths.retain(|p| *p != id);
        // Reminders they placed stay, without a source.
        for effect in self
            .players
            .iter_mut()
            .flat_map(|p| p.status_effects.iter_mut())
        {
            if effect.source == Some(id) {
                effect.source = None;
            }
        }
    }

    /// Mark a player dead. A night death stays secret until announced
    /// at dawn; one with a `cause`, such as an execution, is public as it
    /// happens. With `secretly_alive` the player only registers as dead.
    fn kill(&mut self, name: &str, secretly_alive: bool, cause: Option<DeathCause>) {
        let night = self.phase == Phase::Night;
        let death = Death {
            cause: cause.unwrap_or(if night {
                DeathCause::Night
            } else {
                DeathCause::Day
            }),
            number: self.day_number + u32::from(night),
        };
        let Some(player) = self.players.iter_mut().find(|p| p.name == name) else {
            return;
        };
        let id = player.id;
        let seemed_alive = player.is_alive;
        let was_alive = player.is_truly_alive();
        player.is_alive = false;
        if seemed_alive {
            player.death = Some(death);
        }
        player.secretly_alive = secretly_alive && was_alive;
        // Re-marking a dead player dead is not a new death.
        if was_alive && !self.day.deaths.contains(&id) {
            self.day.deaths.push(id);
        }
        if seemed_alive && cause.is_none() && night {
            self.unannounced.push(id);
        } else if seemed_alive {
            self.day.learned_deaths.push(id);
        }
        // Their block resolves with the death.
        if self.block.as_ref().is_some_and(|b| b.player == id) {
            self.block = None;
        }
    }

    /// Set whose hands were up in a nomination, and everything that follows:
    /// dead votes, who is on the block, and whether a Demon voted.
    fn correct_nomination(
        &mut self,
        at: usize,
        voters: Vec<PlayerId>,
        votes: u32,
        outcomes: &[NominationOutcome],
    ) {
        let record = &mut self.nominations[at];
        record.votes = votes;
        let before = std::mem::replace(&mut record.voters, voters.clone());
        let dead_votes = record.dead_votes.clone();
        let changed = |id: &PlayerId| before.contains(id) != voters.contains(id);
        for id in dead_votes.iter().filter(|id| changed(id)) {
            if let Some(player) = self.players.iter_mut().find(|p| p.id == *id) {
                player.has_used_dead_vote = voters.contains(id);
            }
        }

        self.clear_block();
        for (record, outcome) in self.nominations.iter_mut().zip(outcomes) {
            record.outcome = *outcome;
            match outcome {
                NominationOutcome::OnTheBlock => {
                    self.block = Some(BlockRecord {
                        player: record.player,
                        votes: Some(record.votes),
                        forced: record.judge == Some(JudgeRuling::Pass),
                    });
                    self.tied_votes = None;
                }
                NominationOutcome::TieBlockEmptied => {
                    self.block = None;
                    self.tied_votes = Some(record.votes);
                }
                _ => {}
            }
        }
        // Someone who died since isn't up for execution.
        let died = |id| self.day.deaths.contains(&id);
        if self.block.as_ref().is_some_and(|b| died(b.player)) {
            self.block = None;
        }

        // A Demon at the time may be something else by now, so keep the others.
        let voted = |id: &PlayerId| self.nominations.iter().any(|n| n.voters.contains(id));
        let mut demons = std::mem::take(&mut self.day.demon_voters);
        demons.retain(voted);
        demons.extend(
            (voters.iter().copied())
                .filter(|id| !before.contains(id))
                .filter(|id| self.is_true_category(*id, CharacterType::Demon)),
        );
        self.day.demon_voters = demons;
    }

    fn clear_block(&mut self) {
        self.block = None;
        self.tied_votes = None;
    }

    /// Remove reminders, returning what was removed from whom.
    fn clear_effects(&mut self, cleared: &[ClearedEffect]) -> Vec<(PlayerId, StatusEffect)> {
        let mut removed = Vec::new();
        for c in cleared {
            let source = c.source.as_ref().and_then(|s| self.player_id(s));
            self.update_player(&c.player_name, |p| {
                let Some(idx) = p
                    .status_effects
                    .iter()
                    .position(|e| e.name == c.effect && e.source == source)
                else {
                    return;
                };
                removed.push((p.id, p.status_effects.remove(idx)));
                if let Some(next) = &c.becomes {
                    p.status_effects.insert(
                        idx,
                        StatusEffect {
                            name: next.effect.clone(),
                            source,
                            expires: next.expires,
                        },
                    );
                }
            });
        }
        removed
    }

    /// Enter a new day: count it and start its records fresh.
    fn enter_day(&mut self, cleared: &[ClearedEffect]) {
        let expired = self.clear_effects(cleared);
        self.phase = Phase::Day;
        self.day_number += 1;
        self.tied_votes = None;
        self.nominations.clear();
        self.exiles.clear();
        self.before_dawn = Some(BeforeDawn {
            day: std::mem::take(&mut self.day),
            expired,
        });
        self.day.learned_deaths = self.unannounced.clone();
    }

    /// Undo a dawn that was called too early.
    fn resume_night(&mut self) {
        self.phase = Phase::Night;
        self.day_number = self.day_number.saturating_sub(1);
        self.clear_block();
        if let Some(before) = self.before_dawn.take() {
            let since_dawn = std::mem::replace(&mut self.day, before.day);
            self.day.deaths.extend(since_dawn.deaths);
            self.day
                .former_characters
                .extend(since_dawn.former_characters);
            for (id, effect) in before.expired {
                if let Some(player) = self.players.iter_mut().find(|p| p.id == id) {
                    if !player.status_effects.contains(&effect) {
                        player.status_effects.push(effect);
                    }
                }
            }
        }
    }

    /// Enter the night (or stay in it), resolving everything that only exists
    /// during the day.
    fn enter_night(&mut self, cleared: &[ClearedEffect]) {
        self.clear_effects(cleared);
        self.clear_block();
        if self.is_day() {
            // The town has lived through the day; anything still queued from
            // the previous night is no longer news.
            self.unannounced.clear();
            self.day.ended = true;
            self.day.past_nominations = std::mem::take(&mut self.nominations);
            self.exiles.clear();
            self.before_dawn = None;
        }
        self.phase = Phase::Night;
    }
}

/// Rebuild game state by replaying a sequence of events.
pub fn replay(events: &[GameEvent]) -> Result<GameState, GameError> {
    let first = events.first().ok_or(GameError::EmptyReplay)?;
    let initial = GameState::initial(first.game_id, "");
    Ok(events
        .iter()
        .fold(initial, |state, event| apply(&state, event)))
}
