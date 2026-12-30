//! What has happened so far, a line at a time, and what going back to one of
//! those lines would change. Worked out from the server's log, without drawing.

use std::ops::Range;

use anyhow::{Context as _, Result, bail};
use deaths_door::apply::apply;
use deaths_door::character_type::CharacterType;
use deaths_door::events::{EventPayload, GameEvent, describe_event};
use deaths_door::game_state::{
    ExecutionResult, GameState, NominationOutcome, Phase, PlayerState, StepTransition,
};
use deaths_door::routes::game::HistoryResponse;
use deaths_door::status_effect::PlayerId;
use uuid::Uuid;

use super::plan::capital;
use super::today::votes;
use super::turn::{list, polish, short};

/// What the town is told of a change it can't see.
const SECRET: &str = "A change only you know about.";

/// Something that happened, as the storyteller would say it.
#[derive(Clone, Debug, PartialEq)]
pub struct Thing {
    /// The first event that is part of it. Events count from 1.
    first: i64,
    pub text: String,
    /// What it says while secrets are covered, if that is something else.
    covered: Option<&'static str>,
    /// Whose ability it was.
    pub by: Option<PlayerId>,
    /// The character it belongs to.
    pub character: Option<String>,
    /// Why an answer may have been false.
    pub note: Option<&'static str>,
    kind: Kind,
}

/// What may be told as one with the thing before it.
#[derive(Clone, Debug, PartialEq)]
enum Kind {
    Other,
    /// A day that could still turn out not to have begun.
    Morning,
    Bluffs,
    Reveal,
    /// Players saw it, which nothing takes back.
    Card,
    /// This reminder of this player's was taken off someone, perhaps to go to
    /// someone else.
    Lifted(String, Option<String>),
}

/// The things of one day or night.
#[derive(Clone, Debug, PartialEq)]
pub struct Part {
    pub phase: Phase,
    pub number: u32,
    pub things: Range<usize>,
}

impl Part {
    /// "Night 2"
    pub fn name(&self) -> String {
        name(self.phase, self.number)
    }
}

/// What going back would do.
#[derive(Clone, Debug, PartialEq)]
pub struct Change {
    pub say: String,
    pub detail: String,
    /// How many things it takes back.
    pub count: usize,
}

pub struct Story {
    pub game: Uuid,
    pub version: i64,
    pub things: Vec<Thing>,
    pub parts: Vec<Part>,
    /// The game after each event.
    states: Vec<GameState>,
}

impl Story {
    pub fn read(history: HistoryResponse) -> Result<Self> {
        let game: Uuid = history.game_id.parse()?;
        let mut story = Self {
            game,
            version: history.version,
            things: Vec::new(),
            parts: Vec::new(),
            states: Vec::new(),
        };
        let mut before = GameState::initial(game, "");
        // Seating and dealing are one thing, however many events they took.
        let mut dealing = true;
        for (i, event) in history.events.into_iter().enumerate() {
            let version = i as i64 + 1;
            if event.version != version {
                bail!("event {version} is missing");
            }
            let mut payload = event.payload;
            payload
                .as_object_mut()
                .context("an event isn't an object")?
                .insert("type".into(), event.event_type.into());
            let payload: EventPayload = serde_json::from_value(payload)?;
            let after = apply(&before, &GameEvent::new(game, i as i64, payload.clone()));
            dealing = dealing && is_dealing(&payload);
            if !dealing {
                story.add(version, &payload, &before, &after);
            } else if story.things.is_empty() {
                let text = "Everyone got a character. The first night began.";
                story.push(Thing::new(version, text), &after);
            }
            story.states.push(after.clone());
            before = after;
        }
        Ok(story)
    }

    fn add(&mut self, version: i64, event: &EventPayload, before: &GameState, after: &GameState) {
        if let EventPayload::NightStepSet { step, .. } = event
            && before.step_transition(step) == StepTransition::BackToNight
        {
            self.forget_morning();
            return;
        }
        let Some(mut thing) = tell(version, event, before, after) else {
            return;
        };
        if let Some(last) = self.things.last() {
            let moved = matches!((&last.kind, event),
                (Kind::Lifted(was, from), EventPayload::StatusEffectAdded { effect, source, .. })
                    if was == effect && from == source);
            let again = thing.kind == last.kind && matches!(last.kind, Kind::Bluffs | Kind::Reveal);
            if moved || again {
                thing.first = last.first;
                self.drop_last();
            }
        }
        self.push(thing, after);
    }

    fn push(&mut self, thing: Thing, after: &GameState) {
        let at = self.things.len();
        let (phase, number) = when(after);
        match self.parts.last_mut() {
            Some(part) if (part.phase, part.number) == (phase, number) => part.things.end = at + 1,
            _ => self.parts.push(Part {
                phase,
                number,
                things: at..at + 1,
            }),
        }
        self.things.push(thing);
    }

    fn drop_last(&mut self) {
        self.things.pop();
        if let Some(part) = self.parts.last_mut() {
            part.things.end -= 1;
            if part.things.is_empty() {
                self.parts.pop();
            }
        }
    }

    /// The day was opened too early, and it is the same night as before.
    fn forget_morning(&mut self) {
        while let Some(day) = self.parts.last().filter(|part| part.phase == Phase::Day) {
            let began = self.things[day.things.clone()]
                .iter()
                .any(|thing| thing.kind == Kind::Morning);
            if !began {
                return;
            }
            self.drop_last();
        }
    }

    /// The version to go back to so that `thing` is the last that happened:
    /// right before the next, where the storyteller was about to do that.
    pub fn version_after(&self, thing: usize) -> i64 {
        self.things
            .get(thing + 1)
            .map_or(self.version, |next| next.first - 1)
    }

    fn state(&self, version: i64) -> Option<&GameState> {
        self.states.get(usize::try_from(version - 1).ok()?)
    }

    /// Whether the nights, and secrets of the day, would have to be covered.
    pub fn by_day(&self) -> bool {
        let last = self.states.last();
        last.is_some_and(|game| game.is_day() && game.winner.is_none())
    }

    /// What `thing` says. The town may be looking while `covered`.
    pub fn text(&self, thing: usize, covered: bool) -> String {
        let Some(told) = self.things.get(thing) else {
            return String::new();
        };
        let part = self.parts.iter().find(|part| part.things.contains(&thing));
        match (covered, part, told.covered) {
            (true, Some(part), _) if part.phase == Phase::Night => {
                format!("The last step of {}", part.name().to_lowercase())
            }
            (true, _, Some(instead)) => instead.to_string(),
            _ => told.text.clone(),
        }
    }

    /// What it means to go back until `thing` was the last that happened.
    pub fn going_back(&self, thing: usize, covered: bool) -> Option<Change> {
        let part = self
            .parts
            .iter()
            .find(|part| part.things.contains(&thing))?;
        let then = self.state(self.version_after(thing))?;
        let now = self.states.last()?;
        let place = part.name().to_lowercase();
        let say = if covered && part.phase == Phase::Night {
            format!("Back to {place}")
        } else if thing == part.things.start {
            format!("Back to the start of {place}")
        } else {
            format!(
                "Back to {place}, after {}",
                clause(&self.text(thing, covered))
            )
        };
        let mut detail = vec![standing(then, covered)];
        detail.extend(self.differences(now, then, covered));
        let mut undone = self.things[thing + 1..].iter();
        if !covered && undone.any(|thing| thing.kind == Kind::Card) {
            detail.push("Players still know what they were shown.".into());
        }
        Some(Change {
            say,
            detail: detail.join(" "),
            count: self.things.len() - thing - 1,
        })
    }

    /// Where the game is: "9 alive. Ben is on the block with 6 votes."
    pub fn standing(&self, covered: bool) -> String {
        let last = self.states.last();
        last.map_or(String::new(), |game| standing(game, covered))
    }

    fn differences(&self, now: &GameState, then: &GameState, covered: bool) -> Vec<String> {
        let lives = |game: &GameState, player: &PlayerState| {
            player.is_alive || (covered && game.unannounced.contains(&player.id))
        };
        let mut risen = Vec::new();
        let mut votes = Vec::new();
        let mut fallen = Vec::new();
        let mut gone = Vec::new();
        let mut changed = Vec::new();
        for player in &now.players {
            let Some(was) = then.players.iter().find(|p| p.id == player.id) else {
                gone.push(player.name.as_str());
                continue;
            };
            match (lives(now, player), lives(then, was)) {
                (false, true) => risen.push(was.name.as_str()),
                (true, false) => fallen.push(was.name.as_str()),
                (false, false) if player.has_used_dead_vote && !was.has_used_dead_vote => {
                    votes.push(was.name.as_str());
                }
                _ => {}
            }
            if !covered && player.character_name != was.character_name {
                changed.push(format!("{} is the {} again.", was.name, was.character_name));
            }
        }
        let many = |names: &[&str], one: &str, all: &str| match names {
            [] => None,
            [name] => Some(format!("{name} {one}")),
            [_, _] => Some(format!("{} {all}", list(names))),
            more => Some(format!("{} players {all}", more.len())),
        };
        let mut all = Vec::new();
        all.extend(many(&risen, "is alive again.", "are alive again."));
        all.extend(many(&fallen, "is dead again.", "are dead again."));
        all.extend(many(
            &votes,
            "gets their dead vote back.",
            "get their dead votes back.",
        ));
        all.extend(many(
            &gone,
            "is no longer in the game.",
            "are no longer in the game.",
        ));
        all.extend(changed);
        if now.block.is_some() && then.block.is_none() && then.is_day() {
            all.push("Nobody is on the block.".into());
        }
        if now.winner.is_some() && then.winner.is_none() {
            all.push("The game goes on.".into());
        }
        all
    }

    /// What `player` did and was told, by night, latest first.
    pub fn of(&self, player: PlayerId) -> Vec<(String, &Thing)> {
        let nights = self.parts.iter().rev();
        let nights = nights.filter(|part| part.phase == Phase::Night);
        nights
            .flat_map(|part| {
                let things = self.things[part.things.clone()].iter().rev();
                let theirs = things.filter(|thing| thing.by == Some(player));
                theirs.map(|thing| (part.name(), thing))
            })
            .collect()
    }
}

impl Thing {
    fn new(first: i64, text: impl Into<String>) -> Self {
        Self {
            first,
            text: text.into(),
            covered: None,
            by: None,
            character: None,
            note: None,
            kind: Kind::Other,
        }
    }

    fn secret(mut self) -> Self {
        self.covered = Some(SECRET);
        self
    }

    fn by(mut self, player: Option<&PlayerState>, game: &GameState) -> Self {
        if let Some(player) = player {
            self.by = Some(player.id);
            self.character = Some(game.player_out(player).true_character);
        }
        self
    }

    /// What it says where it is plain whose it is: "Theo poisoned Maya." is
    /// "Poisoned Maya." on Theo's own sheet.
    pub fn without(&self, name: &str) -> String {
        let rest = self.text.strip_prefix(name).map(str::trim_start);
        let rest = rest.unwrap_or(&self.text);
        let rest = rest.strip_prefix("was ").unwrap_or(rest);
        let text = capital(rest);
        let text = text.strip_suffix('.').unwrap_or(&text);
        text.replace(". Told ", ", told ")
    }
}

pub fn name(phase: Phase, number: u32) -> String {
    match phase {
        Phase::Day => format!("Day {number}"),
        _ => format!("Night {number}"),
    }
}

fn when(game: &GameState) -> (Phase, u32) {
    match game.phase {
        Phase::Day => (Phase::Day, game.day_number),
        night => (night, game.day_number + 1),
    }
}

/// Who is alive and who is on the block. The town doesn't know of deaths that
/// weren't announced, so they don't count while `covered`.
fn standing(game: &GameState, covered: bool) -> String {
    let secret = if covered { game.unannounced.len() } else { 0 };
    let alive = game.players.iter().filter(|p| p.is_alive).count() + secret;
    let block = game.chopping_block().map(|block| {
        let with = block.votes.map(|count| format!(" with {}", votes(count)));
        format!(
            " {} is on the block{}.",
            block.player_name,
            with.unwrap_or_default()
        )
    });
    format!("{alive} alive.{}", block.unwrap_or_default())
}

/// The first sentence, to go on from "after".
fn clause(text: &str) -> String {
    let first = text.split(". ").next().unwrap_or(text);
    let first = first.strip_suffix('.').unwrap_or(first);
    let ours = ["A ", "Nobody ", "The "];
    if ours.iter().any(|start| first.starts_with(start)) {
        first[..1].to_lowercase() + &first[1..]
    } else {
        first.to_string()
    }
}

/// Part of getting a game ready, when nothing else has happened yet.
fn is_dealing(event: &EventPayload) -> bool {
    match event {
        EventPayload::StatusEffectAdded { effect, .. } => {
            ["Is the Drunk", "Is the Lunatic"].contains(&effect.as_str())
        }
        EventPayload::GameCreated { .. }
        | EventPayload::RoleIncluded { .. }
        | EventPayload::RolesIncluded { .. }
        | EventPayload::RoleRemoved { .. }
        | EventPayload::RoleVisibilitySet { .. }
        | EventPayload::PlayerAdded { .. }
        | EventPayload::TravelerAdded { .. }
        | EventPayload::PlayerRemoved { .. }
        | EventPayload::PlayerRenamed { .. }
        | EventPayload::PlayersReordered { .. }
        | EventPayload::CharactersSwapped { .. }
        | EventPayload::DemonBluffsSet { .. } => true,
        _ => false,
    }
}

/// `None` for what only the app keeps track of, such as the step of the night.
fn tell(
    version: i64,
    event: &EventPayload,
    before: &GameState,
    after: &GameState,
) -> Option<Thing> {
    let thing = |text: String| Thing::new(version, polish(&text));
    let number = when(after).1;
    Some(match event {
        EventPayload::NightStepSet { .. } if when(before) == when(after) => return None,
        EventPayload::NightStepSet { .. }
        | EventPayload::DayBegan { .. }
        | EventPayload::NightBegan { .. } => {
            if after.is_day() {
                let quiet = after.unannounced.is_empty();
                let nobody = if quiet { " Nobody had died." } else { "" };
                Thing {
                    kind: Kind::Morning,
                    ..thing(format!("Day {number} began.{nobody}"))
                }
            } else {
                thing(format!("Night {number} began."))
            }
        }

        EventPayload::GameCreated { .. }
        | EventPayload::RoleVisibilitySet { .. }
        | EventPayload::RoleIncluded { .. }
        | EventPayload::RolesIncluded { .. }
        | EventPayload::RoleRemoved { .. } => return None,
        EventPayload::FirstNightSet { .. } => thing(describe_event(event) + ".").secret(),

        EventPayload::PlayerAdded { player_name, .. } => {
            thing(format!("{player_name} joined the game."))
        }
        EventPayload::TravelerAdded {
            player_name,
            traveler_name,
            ..
        } => thing(format!("{player_name} joined as the {traveler_name}.")),
        EventPayload::PlayerRemoved { player_name } => {
            thing(format!("{player_name} left the game."))
        }
        EventPayload::PlayerRenamed { old_name, new_name } => {
            thing(format!("{old_name} is now called {new_name}."))
        }
        EventPayload::PlayersReordered { .. } => thing("The seats were changed.".into()),
        EventPayload::CharactersSwapped { name1, name2, .. } => {
            thing(format!("{name1} and {name2} swapped characters.")).secret()
        }
        EventPayload::CharacterChanged {
            player_name,
            character_name,
            ..
        } => Thing {
            character: Some(character_name.clone()),
            ..thing(format!("{player_name} became the {character_name}.")).secret()
        },
        EventPayload::PlayerAlignmentSet {
            player_name,
            alignment,
        } => thing(format!("{player_name} is {alignment} now.")).secret(),

        EventPayload::PlayerAliveSet {
            player_name,
            is_alive,
            secretly_alive,
            ..
        } => tell_of_life(version, player_name, *is_alive, *secretly_alive, before),
        EventPayload::DeathAnnounced { player_name } => {
            thing(format!("{player_name}'s death was announced."))
        }
        EventPayload::DeadVoteUsedSet {
            player_name,
            has_used_dead_vote,
        } => thing(if *has_used_dead_vote {
            format!("{player_name} used their dead vote.")
        } else {
            format!("{player_name} got their dead vote back.")
        }),

        EventPayload::StatusEffectAdded {
            player_name,
            effect,
            source,
            ..
        } => tell_of_reminder(version, player_name, effect, source.as_deref(), before),
        EventPayload::StatusEffectRemoved {
            player_name,
            effect,
            source,
        } => Thing {
            kind: Kind::Lifted(effect.clone(), source.clone()),
            ..thing(format!("“{}” was taken off {player_name}.", short(effect))).secret()
        },
        EventPayload::DemonBluffsSet { bluffs } => Thing {
            kind: Kind::Bluffs,
            ..thing(match bluffs.as_slice() {
                [] => "The bluffs were cleared.".into(),
                bluffs => format!("The bluffs were set to {}.", list(bluffs)),
            })
            .secret()
        },

        EventPayload::ChoppingBlockSet { player_name, .. } => {
            thing(format!("{player_name} was put on the block."))
        }
        EventPayload::ChoppingBlockCleared => thing("The block was emptied.".into()),
        EventPayload::NominationRecorded {
            player_name,
            votes: count,
            nominator,
            outcome,
            judge,
            ..
        } => {
            let whom = match nominator {
                Some(by) if by == player_name => format!("{by} nominated themself"),
                Some(by) => format!("{by} nominated {player_name}"),
                None => format!("{player_name} was nominated"),
            };
            let result = match outcome.unwrap_or_else(|| before.resolve_votes(*count)) {
                NominationOutcome::OnTheBlock => "on the block".into(),
                NominationOutcome::TieBlockEmptied => "a tie".into(),
                _ => format!("{} needed", before.votes_to_take_block()),
            };
            let judge = judge.map_or("", |_| " The Judge ruled.");
            thing(format!("{whom}. {}, {result}.{judge}", votes(*count)))
        }
        EventPayload::NominationCorrected {
            player_name,
            votes: count,
            ..
        } => thing(format!(
            "The vote on {player_name} was corrected to {}.",
            votes(*count)
        )),
        EventPayload::ExileRecorded {
            player_name,
            votes: count,
            exiled,
            ..
        } => thing(if *exiled {
            format!("{player_name} was exiled. {}.", votes(*count))
        } else {
            let needed = before.exile_threshold();
            format!(
                "{player_name} was not exiled. {}, {needed} needed.",
                votes(*count)
            )
        }),
        EventPayload::PlayerExecuted {
            player_name,
            result,
            ..
        } => match result {
            ExecutionResult::Died => thing(format!("{player_name} was executed.")),
            ExecutionResult::Survived => {
                thing(format!("{player_name} was executed, but survived."))
            }
            // The town saw an ordinary execution.
            ExecutionResult::AppearsDead => thing(format!(
                "{player_name} was executed, and lives on in secret."
            ))
            .secret(),
        },
        EventPayload::DayEnded => thing("Nobody was executed.".into()),

        EventPayload::InfoShown {
            step,
            players,
            shown,
        } => tell_of_card(version, step, players, shown, before),

        EventPayload::GameEnded { winner } => thing(match before.winner {
            None => format!("{} won.", capital(winner)),
            Some(_) => format!("The winner was changed to {winner}."),
        }),
        EventPayload::RolesRevealed { .. } => Thing {
            kind: Kind::Reveal,
            ..thing("Characters were shown on the TV.".into())
        },
    })
}

/// Who runs the step being taken, if it is a character's.
fn at_their_step(game: &GameState) -> Option<&PlayerState> {
    let step = &game.current_night_step;
    let mut players = game.players.iter();
    players.find(|p| p.is_truly_alive() && game.player_out(p).true_character == *step)
}

fn tell_of_life(
    version: i64,
    name: &str,
    alive: bool,
    secretly: bool,
    before: &GameState,
) -> Thing {
    let thing = |text: String| Thing::new(version, polish(&text));
    if alive {
        return thing(format!("{name} is alive again."));
    }
    if secretly {
        return thing(format!(
            "{name} seems to have died, and lives on in secret."
        ))
        .secret();
    }
    let killer = at_their_step(before).filter(|_| !before.is_day());
    let demon = |player: &&PlayerState| {
        let character = before.get_character(&player.character_name);
        character.is_some_and(|c| c.category == CharacterType::Demon)
    };
    match killer {
        Some(by) if by.name == name => thing(format!("{name} died.")).by(killer, before),
        Some(by) if demon(&by) => thing(format!("{} killed {name}.", by.name)).by(killer, before),
        // Something else at this step, or the storyteller's own doing.
        _ => {
            let character = before.get_character(&before.current_night_step);
            Thing {
                character: character
                    .filter(|_| !before.is_day())
                    .map(|c| c.name.clone()),
                ..thing(format!("{name} died."))
            }
        }
    }
}

fn tell_of_reminder(
    version: i64,
    name: &str,
    effect: &str,
    source: Option<&str>,
    before: &GameState,
) -> Thing {
    let from = source.and_then(|source| before.get_player(source));
    let by = from.map(|p| p.name.as_str());
    // They chose this player, rather than the storyteller for them.
    let chose = from.is_some_and(|from| {
        let steps = before.get_night_steps();
        let step = steps.iter().find(|s| s.name == before.current_night_step);
        let noted = ["Gambler", "Snake Charmer", "Sailor", "Professor"];
        step.is_some_and(|step| {
            (step.choose == 1 || step.name == "Innkeeper")
                && step.name == before.player_out(from).true_character
                && !noted.contains(&step.name.as_str())
        })
    });
    let (text, theirs) = match (effect, by) {
        ("Is the Drunk" | "Is the Lunatic", _) => {
            (format!("{name} {}.", effect.replacen("Is", "is", 1)), false)
        }
        ("No Ability", None) => (format!("{name} used their ability."), false),
        ("No Ability", Some(by)) if by == name => (format!("{name} used their ability."), true),
        ("Poisoned", Some(by)) if chose => (format!("{by} poisoned {name}."), true),
        ("Safe", Some(by)) if chose => (format!("{by} protected {name}."), true),
        (effect, Some(by)) if chose && effect.ends_with("Master") => {
            (format!("{by} chose {name} as their master."), true)
        }
        (_, Some(by)) if chose => (format!("{by} chose {name}."), true),
        _ => (
            format!("{name} got the reminder “{}”.", short(effect)),
            false,
        ),
    };
    let mut thing = Thing::new(version, polish(&text)).by(from, before).secret();
    if !theirs {
        thing.by = None;
    }
    thing
}

fn tell_of_card(
    version: i64,
    step: &str,
    players: &[String],
    shown: &str,
    before: &GameState,
) -> Thing {
    let who = list(players);
    let were = if players.len() == 1 { "was" } else { "were" };
    let named = |text: &str| {
        let names = text.split(", ").flat_map(|some| some.split(" and "));
        let known: Vec<&str> = names.collect();
        !known.is_empty() && known.iter().all(|name| before.get_player(name).is_some())
    };
    let answers = |text: &str| text == "yes" || text == "no" || text.parse::<u32>().is_ok();
    let (text, kind) = match shown.split_once(" for ") {
        Some((told, chosen)) if answers(told) => {
            (format!("{who} chose {chosen}. Told {told}."), Kind::Card)
        }
        _ if named(shown) => (format!("{who} chose {shown}."), Kind::Other),
        _ if answers(shown) => (format!("{who} {were} told {shown}."), Kind::Card),
        _ => (format!("{who} {were} shown {shown}."), Kind::Card),
    };
    let only = match players {
        [only] => before.get_player(only),
        _ => None,
    };
    let note = only.and_then(|player| {
        let drunk = player
            .status_effects
            .iter()
            .any(|e| e.name.starts_with("Drunk") || e.name == "Is the Drunk");
        match (player.has_effect("Poisoned"), drunk) {
            (true, _) => Some("They were poisoned."),
            (_, true) => Some("They were drunk."),
            _ => None,
        }
    });
    let character = before.get_character(step).map(|c| c.name.clone());
    let thing = Thing::new(version, polish(&text)).by(only, before).secret();
    Thing {
        character: thing.character.clone().or(character),
        note,
        kind,
        ..thing
    }
}
