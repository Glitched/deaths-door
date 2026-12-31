//! What the storyteller does and shows at each night step.
//!
//! The server works out the true answer and whether the player has to be given
//! it. The storyteller decides what they are actually shown.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::alignment::Alignment;
use crate::character::{Character, CharacterOut};
use crate::character_type::CharacterType;
use crate::game_state::{ExecutionResult, GameState, PlayerState};
use crate::night_step::{NightStep, Wakes};
use crate::status_effect::{PlayerId, IS_THE_DRUNK};

/// A night step with everything needed to run it.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct NightStepOut {
    #[serde(flatten)]
    pub step: NightStep,
    /// The players to wake.
    pub wake: Vec<String>,
    /// Why there is nothing to do at this step tonight, e.g. "Nobody was
    /// executed today". `null` when it should be run.
    pub skip: Option<String>,
    /// What to record first for `cards` to be complete.
    pub missing: Option<String>,
    /// Reminders this character places. Add one to a chosen player with
    /// `POST /players/add_status_effect`.
    pub reminders: Vec<String>,
    /// What to show, one card per player or group learning something.
    pub cards: Vec<NightCard>,
}

/// Something to show a player.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct NightCard {
    pub show_to: Vec<String>,
    pub title: String,
    /// The true answer. Show this unless `honesty` lets you do otherwise.
    pub truth: CardContent,
    pub honesty: Honesty,
    /// Why the answer may or must be false, e.g. "Alice is poisoned". Empty when
    /// it must be true.
    pub reasons: Vec<String>,
    /// What they were shown at this step before, oldest first. Only has what was
    /// recorded with `POST /game/night/shown`.
    pub previously_shown: Vec<ShownInfo>,
}

/// Whether the player has to be given the true answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum Honesty {
    MustBeTrue,
    /// The player is drunk or poisoned, or someone may register as something
    /// they are not. The truth is allowed too.
    MayBeFalse,
    /// A Vortox is in play.
    MustBeFalse,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct ShownInfo {
    pub night: u32,
    pub shown: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct PlayerCharacter {
    pub player: String,
    pub character: CharacterOut,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct PickAnswer {
    pub player: String,
    /// Why picking them gets this answer, e.g. "Demon".
    pub because: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum CardContent {
    Number {
        value: u32,
        /// Every number you may show.
        can_show: Vec<u32>,
    },
    YesNo {
        value: bool,
    },
    /// One of `players` is `character`.
    OneOfPlayers {
        /// `null` when you choose which character to show.
        character: Option<CharacterOut>,
        players: Vec<String>,
        /// How many more players of your choice to point to.
        add_players: u32,
    },
    /// No character of this type is in play.
    NoneInPlay {
        category: CharacterType,
    },
    /// Players and what each of them is.
    PlayerCharacters {
        entries: Vec<PlayerCharacter>,
    },
    Characters {
        characters: Vec<CharacterOut>,
    },
    MinionInfo {
        demons: Vec<String>,
        minions: Vec<String>,
    },
    DemonInfo {
        minions: Vec<String>,
        bluffs: Vec<CharacterOut>,
        /// Players who wrongly believe they are the Demon.
        lunatics: Vec<String>,
    },
    /// "You are" this character now.
    NewCharacter {
        character: CharacterOut,
        alignment: Alignment,
    },
    /// Answer yes if the player picks any of `yes`, otherwise no.
    YesIfPicked {
        yes: Vec<PickAnswer>,
        /// Picking these may get a yes, if you like.
        maybe: Vec<PickAnswer>,
    },
    /// Show the whole Grimoire.
    Grimoire,
    /// Depends on what the player picks, or on what only you know.
    YouDecide {
        instruction: String,
    },
}

/// What a step works out to, before the parts common to every step.
#[derive(Default)]
struct Plan {
    wake: Vec<PlayerId>,
    skip: Option<String>,
    missing: Option<String>,
    cards: Vec<NightCard>,
}

fn list(names: &[&str]) -> String {
    match names {
        [] => String::new(),
        [only] => only.to_string(),
        [init @ .., last] => format!("{} and {last}", init.join(", ")),
    }
}

fn names(players: &[&PlayerState]) -> Vec<String> {
    players.iter().map(|p| p.name.clone()).collect()
}

/// Who a player is, and what state their ability is in.
impl GameState {
    /// The character a player really is. The Drunk and the Lunatic hold the
    /// character they believe they are.
    pub fn true_character(&self, player: &PlayerState) -> Option<&'static Character> {
        let script = self.get_script()?;
        if player.has_effect(IS_THE_DRUNK) {
            return script.get_character("Drunk");
        }
        script.get_any(player.acting_character())
    }

    fn true_category(&self, player: &PlayerState) -> Option<CharacterType> {
        self.true_character(player).map(|c| c.category)
    }

    pub(crate) fn is_true_category(&self, id: PlayerId, category: CharacterType) -> bool {
        self.players
            .iter()
            .any(|p| p.id == id && self.true_category(p) == Some(category))
    }

    fn of_category(&self, category: CharacterType) -> Vec<&PlayerState> {
        self.players
            .iter()
            .filter(|p| self.true_category(p) == Some(category))
            .collect()
    }

    /// Why a player's ability may not work: each drunk or poisoned reminder,
    /// being the Drunk, or a Minstrel's day. The Barista overrides them all.
    /// A reminder from someone who is drunk or poisoned themself does nothing.
    pub fn impairments(&self, player: &PlayerState) -> Vec<String> {
        self.impairments_seen_from(player, &mut vec![player.id])
    }

    /// The same, but nothing from those already being asked about counts. So
    /// two players who impair each other are both impaired.
    fn impairments_seen_from(&self, player: &PlayerState, seen: &mut Vec<PlayerId>) -> Vec<String> {
        if player.has_effect("Sober & Healthy") {
            return Vec::new();
        }
        let name = &player.name;
        let mut reasons = Vec::new();
        if player.has_effect(IS_THE_DRUNK) {
            reasons.push(format!("{name} is the Drunk"));
        }
        for effect in &player.status_effects {
            let state = match effect.name.as_str() {
                "Poisoned" => "poisoned",
                e if e.starts_with("Drunk") => "drunk",
                _ => continue,
            };
            let own = effect.source == Some(player.id);
            if !own && !self.is_sober(effect.source, seen) {
                continue;
            }
            let by = effect
                .source
                .filter(|id| *id != player.id)
                .and_then(|id| self.player_name(id))
                .map(|source| format!(" (from {source})"))
                .unwrap_or_default();
            let reason = format!("{name} is {state}{by}");
            if !reasons.contains(&reason) {
                reasons.push(reason);
            }
        }
        let everyone_drunk = self.players.iter().any(|p| {
            p.has_effect("Everyone Is Drunk") || p.has_effect("Everyone Is Drunk Until Dusk")
        });
        if everyone_drunk && !player.acts_as("Minstrel") && !self.is_traveler(player) {
            reasons.push(format!("{name} is drunk (from the Minstrel)"));
        }
        reasons
    }

    /// Whether a reminder's source is neither drunk nor poisoned.
    fn is_sober(&self, source: Option<PlayerId>, seen: &mut Vec<PlayerId>) -> bool {
        let Some(source) = self.players.iter().find(|p| Some(p.id) == source) else {
            return true;
        };
        if seen.contains(&source.id) {
            return false;
        }
        seen.push(source.id);
        let sober = self.impairments_seen_from(source, seen).is_empty();
        seen.pop();
        sober
    }

    /// Whether the Exorcist chose this Demon tonight, so they don't wake.
    fn is_exorcised(&self, player: &PlayerState) -> bool {
        self.true_category(player) == Some(CharacterType::Demon)
            && player.status_effects.iter().any(|e| {
                let source = self.players.iter().find(|p| Some(p.id) == e.source);
                e.name == "Chosen"
                    && source
                        .is_some_and(|p| p.acts_as("Exorcist") && self.impairments(p).is_empty())
            })
    }

    /// Whether a player's ability works right now.
    pub(crate) fn is_able(&self, player: &PlayerState) -> bool {
        !player.has_effect("No Ability") && self.impairments(player).is_empty()
    }

    /// Which night this is or, by day, which one comes next.
    pub(crate) fn night_number(&self) -> u32 {
        self.day_number + 1
    }

    /// Died tonight, as opposed to during the day.
    fn died_tonight(&self, id: PlayerId) -> bool {
        !self.is_day() && self.unannounced.contains(&id)
    }

    /// Players who died during the day that just ended.
    fn died_today(&self) -> Vec<&PlayerState> {
        self.players
            .iter()
            .filter(|p| self.day.deaths.contains(&p.id) && !self.unannounced.contains(&p.id))
            .collect()
    }
}

/// Building cards.
impl GameState {
    /// Whether `player` has to be given the truth. `registering` lists others
    /// whose ability may change the answer.
    fn honesty(&self, player: &PlayerState, registering: Vec<String>) -> (Honesty, Vec<String>) {
        let mut reasons = self.impairments(player);
        let vortox = self
            .players
            .iter()
            .any(|p| p.acts_as("Vortox") && p.is_truly_alive() && self.is_able(p));
        let is_townsfolk = self
            .get_character(&player.character_name)
            .is_some_and(|c| c.category == CharacterType::Townsfolk);
        if vortox && is_townsfolk && !player.has_effect("Sober & Healthy") {
            reasons.push("a Vortox is in play".to_string());
            return (Honesty::MustBeFalse, reasons);
        }
        reasons.extend(registering);
        if reasons.is_empty() {
            (Honesty::MustBeTrue, reasons)
        } else {
            (Honesty::MayBeFalse, reasons)
        }
    }

    /// A card for what `player`'s own ability tells them.
    fn card(&self, player: &PlayerState, title: &str, truth: CardContent) -> NightCard {
        self.card_with(player, title, truth, Vec::new())
    }

    fn card_with(
        &self,
        player: &PlayerState,
        title: &str,
        truth: CardContent,
        registering: Vec<String>,
    ) -> NightCard {
        let (honesty, reasons) = self.honesty(player, registering);
        NightCard {
            show_to: vec![player.name.clone()],
            title: title.to_string(),
            truth,
            honesty,
            reasons,
            previously_shown: Vec::new(),
        }
    }

    /// A card for something that isn't an ability, so it is always true.
    fn plain_card(&self, show_to: &[&PlayerState], title: &str, truth: CardContent) -> NightCard {
        NightCard {
            show_to: names(show_to),
            title: title.to_string(),
            truth,
            honesty: Honesty::MustBeTrue,
            reasons: Vec::new(),
            previously_shown: Vec::new(),
        }
    }

    /// A card for a number, which `count` works out from the set of evil
    /// players. A Recluse or Spy who changes the result makes other answers
    /// possible. `range` is what could be believed from a drunk or poisoned
    /// player.
    fn number_card(
        &self,
        player: &PlayerState,
        title: &str,
        range: (u32, u32),
        count: impl Fn(&BTreeSet<PlayerId>) -> u32,
    ) -> NightCard {
        let evil: BTreeSet<PlayerId> = self
            .players
            .iter()
            .filter(|p| p.alignment == "evil")
            .map(|p| p.id)
            .collect();
        let truth = count(&evil);

        // Try every way the Recluse and the Spy could register.
        let mut possible = BTreeSet::from([truth]);
        let mut registering = Vec::new();
        let mut ways = vec![evil];
        for p in self.players.iter().filter(|p| self.is_able(p)) {
            let (character, side) = match p.alignment.as_str() {
                "good" if p.acts_as("Recluse") => ("Recluse", "evil"),
                "evil" if p.acts_as("Spy") => ("Spy", "good"),
                _ => continue,
            };
            let flipped: Vec<BTreeSet<PlayerId>> = ways
                .iter()
                .map(|way| way ^ &BTreeSet::from([p.id]))
                .collect();
            if ways
                .iter()
                .zip(&flipped)
                .any(|(way, other)| count(way) != count(other))
            {
                registering.push(format!("{} (the {character}) may count as {side}", p.name));
            }
            possible.extend(flipped.iter().map(&count));
            ways.extend(flipped);
        }

        let impaired = !self.impairments(player).is_empty();
        let mut card = self.card_with(
            player,
            title,
            CardContent::Number {
                value: truth,
                can_show: Vec::new(),
            },
            registering,
        );
        let (low, high) = (range.0.min(truth), range.1.max(truth));
        // There is always a false answer to give.
        let high = if low == high { high + 1 } else { high };
        let can_show = match card.honesty {
            Honesty::MustBeTrue => vec![truth],
            Honesty::MustBeFalse => (low..=high).filter(|n| *n != truth).collect(),
            Honesty::MayBeFalse if impaired => (low..=high).collect(),
            Honesty::MayBeFalse => possible.into_iter().collect(),
        };
        card.truth = CardContent::Number {
            value: truth,
            can_show,
        };
        card
    }

    /// Players with their true characters, as the Undertaker and others learn
    /// them. A Recluse or Spy may show as something else.
    fn reveal_card(&self, player: &PlayerState, title: &str, of: &[&PlayerState]) -> NightCard {
        let registering = of.iter().filter_map(|p| self.misregisters(p)).collect();
        let entries = of
            .iter()
            .filter_map(|p| {
                Some(PlayerCharacter {
                    player: p.name.clone(),
                    character: self.true_character(p)?.to_out(),
                })
            })
            .collect();
        self.card_with(
            player,
            title,
            CardContent::PlayerCharacters { entries },
            registering,
        )
    }

    fn misregisters(&self, player: &PlayerState) -> Option<String> {
        let (character, as_what) = if player.acts_as("Recluse") {
            ("Recluse", "a Minion or Demon")
        } else if player.acts_as("Spy") {
            ("Spy", "a Townsfolk or Outsider")
        } else {
            return None;
        };
        self.is_able(player)
            .then(|| format!("{} (the {character}) may show as {as_what}", player.name))
    }

    fn with_effect(&self, effect: &str) -> Option<&PlayerState> {
        self.players.iter().find(|p| p.has_effect(effect))
    }

    /// Travelers join without an alignment, which counts need.
    fn needs_alignment(&self, players: &[&PlayerState]) -> Option<String> {
        let unknown: Vec<&str> = players
            .iter()
            .filter(|p| p.alignment != "good" && p.alignment != "evil")
            .map(|p| p.name.as_str())
            .collect();
        (!unknown.is_empty()).then(|| format!("Set the alignment of {}", list(&unknown)))
    }
}

/// The steps.
impl GameState {
    /// Tonight's steps, in order, with what to show at each.
    pub fn night_steps_out(&self) -> Vec<NightStepOut> {
        self.get_night_steps()
            .into_iter()
            .map(|step| self.night_step_out(step))
            .collect()
    }

    fn night_step_out(&self, step: &NightStep) -> NightStepOut {
        let holders = self.step_holders(step);
        let mut plan = self.plan_step(step, &holders);

        let mut wake: Vec<PlayerId> = match step.wakes {
            Wakes::Holder => holders.iter().map(|p| p.id).collect(),
            Wakes::Nobody => Vec::new(),
            Wakes::Demon => self.living_demons().iter().map(|p| p.id).collect(),
            Wakes::Minions => self
                .of_category(CharacterType::Minion)
                .iter()
                .map(|p| p.id)
                .collect(),
        };
        wake.extend(
            plan.wake
                .iter()
                .copied()
                .filter(|id| !holders.iter().any(|p| p.id == *id)),
        );

        let spent = step.wakes == Wakes::Holder
            && !holders.is_empty()
            && holders.iter().all(|p| p.has_effect("No Ability"));
        if spent && plan.skip.is_none() {
            let who: Vec<&str> = holders.iter().map(|p| p.name.as_str()).collect();
            plan.skip = Some(format!("No ability left: {}", list(&who)));
        }
        let exorcised = step.wakes == Wakes::Holder
            && !holders.is_empty()
            && holders.iter().all(|p| self.is_exorcised(p));
        if exorcised {
            wake.clear();
            // Whoever the Pukka poisoned last night still dies.
            let owes = holders.iter().any(|holder| {
                let mut effects = self.players.iter().flat_map(|p| &p.status_effects);
                holder.acts_as("Pukka")
                    && effects.any(|e| e.name == "Poisoned" && e.source == Some(holder.id))
            });
            if !owes && plan.skip.is_none() {
                let who: Vec<&str> = holders.iter().map(|p| p.name.as_str()).collect();
                plan.skip = Some(format!("The Exorcist chose {}", list(&who)));
            }
        }
        if plan.skip.is_some() {
            plan.missing = None;
            plan.cards.clear();
            wake.clear();
        }
        for card in &mut plan.cards {
            card.previously_shown = self.previously_shown(&step.name, &card.show_to);
        }

        NightStepOut {
            step: step.clone(),
            wake: self
                .players
                .iter()
                .filter(|p| wake.contains(&p.id))
                .map(|p| p.name.clone())
                .collect(),
            skip: plan.skip,
            missing: plan.missing,
            reminders: self
                .get_character(&step.name)
                .map(|c| c.status_effects.clone())
                .unwrap_or_default()
                .into_iter()
                .filter(|e| e != "No Ability")
                .collect(),
            cards: plan.cards,
        }
    }

    fn previously_shown(&self, step: &str, show_to: &[String]) -> Vec<ShownInfo> {
        self.shown
            .iter()
            .filter(|s| {
                s.step == step
                    && s.players.iter().any(|id| {
                        self.player_name(*id)
                            .is_some_and(|name| show_to.iter().any(|n| n == name))
                    })
            })
            .map(|s| ShownInfo {
                night: s.night,
                shown: s.shown.clone(),
            })
            .collect()
    }

    fn living_demons(&self) -> Vec<&PlayerState> {
        let mut demons = self.of_category(CharacterType::Demon);
        demons.retain(|p| p.is_truly_alive());
        demons
    }

    fn plan_step(&self, step: &NightStep, holders: &[&PlayerState]) -> Plan {
        let mut plan = match step.name.as_str() {
            "Minion Info" => self.plan_minion_info(),
            "Demon Info" => self.plan_demon_info(),
            "Scarlet Woman" => self.plan_scarlet_woman(holders),
            "Barber" | "Sweetheart" => Plan {
                skip: self.unless_dead(holders, |p| self.day.deaths.contains(&p.id), "today"),
                ..Plan::default()
            },
            "Moonchild" => Plan {
                skip: self.unless_dead(
                    holders,
                    |p| self.day.learned_deaths.contains(&p.id),
                    "before tonight",
                ),
                ..Plan::default()
            },
            "Grandmother" if !self.is_first_night => Plan {
                skip: (!self
                    .players
                    .iter()
                    .any(|p| p.has_effect("Grandchild") && self.died_tonight(p.id)))
                .then(|| "The grandchild didn't die tonight".to_string()),
                ..Plan::default()
            },
            "Godfather" if !self.is_first_night => Plan {
                skip: (!self
                    .died_today()
                    .iter()
                    .any(|p| self.true_category(p) == Some(CharacterType::Outsider)))
                .then(|| "No Outsider died today".to_string()),
                ..Plan::default()
            },
            "Zombuul" => Plan {
                skip: (!self.died_today().is_empty()).then(|| {
                    let died = self.died_today();
                    let died: Vec<&str> = died.iter().map(|p| p.name.as_str()).collect();
                    format!("Someone died today: {}", list(&died))
                }),
                ..Plan::default()
            },
            "Witch" => Plan {
                skip: (self.living_player_count() <= 3)
                    .then(|| "Only 3 players live, so the Witch has no ability".to_string()),
                ..Plan::default()
            },
            _ => Plan::default(),
        };
        for holder in holders {
            self.plan_holder(step, holder, &mut plan);
        }
        plan
    }

    fn unless_dead(
        &self,
        holders: &[&PlayerState],
        died: impl Fn(&PlayerState) -> bool,
        when: &str,
    ) -> Option<String> {
        (!holders.iter().any(|p| died(p))).then(|| {
            let who: Vec<&str> = holders.iter().map(|p| p.name.as_str()).collect();
            format!("{} didn't die {when}", list(&who))
        })
    }

    /// Cards for one player holding the step's character.
    fn plan_holder(&self, step: &NightStep, holder: &PlayerState, plan: &mut Plan) {
        let you_decide = |instruction: &str| CardContent::YouDecide {
            instruction: instruction.to_string(),
        };
        match step.name.as_str() {
            "Washerwoman" => self.plan_one_of_two(
                holder,
                "Washerwoman's Townsfolk",
                "Washerwoman's Wrong",
                CharacterType::Townsfolk,
                plan,
            ),
            "Librarian" => self.plan_one_of_two(
                holder,
                "Librarian's Outsider",
                "Librarian's Wrong",
                CharacterType::Outsider,
                plan,
            ),
            "Investigator" => self.plan_one_of_two(
                holder,
                "Investigator's Minion",
                "Investigator's Wrong",
                CharacterType::Minion,
                plan,
            ),
            "Chef" => {
                let seats: Vec<PlayerId> = self.players.iter().map(|p| p.id).collect();
                let pairs = move |evil: &BTreeSet<PlayerId>| {
                    // Two players are neighbors once, not on both sides.
                    let count = if seats.len() > 2 {
                        seats.len()
                    } else {
                        seats.len() / 2
                    };
                    (0..count)
                        .filter(|&i| {
                            evil.contains(&seats[i]) && evil.contains(&seats[(i + 1) % seats.len()])
                        })
                        .count() as u32
                };
                let evil = self
                    .players
                    .iter()
                    .filter(|p| p.alignment == "evil")
                    .count() as u32;
                plan.missing = self.needs_alignment(&self.players.iter().collect::<Vec<_>>());
                plan.cards.push(self.number_card(
                    holder,
                    "Pairs of evil neighbors",
                    (0, evil.saturating_sub(1)),
                    pairs,
                ));
            }
            "Empath" => {
                let neighbors: Vec<&PlayerState> = self
                    .living_neighbors(holder.id)
                    .iter()
                    .filter_map(|name| self.get_player(name))
                    .collect();
                let ids: Vec<PlayerId> = neighbors.iter().map(|p| p.id).collect();
                plan.missing = self.needs_alignment(&neighbors);
                plan.cards.push(self.number_card(
                    holder,
                    "Evil living neighbors",
                    (0, ids.len() as u32),
                    |evil| ids.iter().filter(|id| evil.contains(id)).count() as u32,
                ));
            }
            "Oracle" => {
                let dead: Vec<&PlayerState> = self.players.iter().filter(|p| !p.is_alive).collect();
                let ids: Vec<PlayerId> = dead.iter().map(|p| p.id).collect();
                plan.missing = self.needs_alignment(&dead);
                plan.cards.push(self.number_card(
                    holder,
                    "Dead evil players",
                    (0, ids.len() as u32),
                    |evil| ids.iter().filter(|id| evil.contains(id)).count() as u32,
                ));
            }
            "Clockmaker" => match self.steps_to_minion() {
                Some(steps) => plan.cards.push(self.number_card(
                    holder,
                    "Steps from the Demon to its nearest Minion",
                    (1, self.players.len() as u32 / 2),
                    |_| steps,
                )),
                None => plan.missing = Some("Add a Demon and a Minion".to_string()),
            },
            "Juggler" => {
                let correct = self
                    .players
                    .iter()
                    .flat_map(|p| &p.status_effects)
                    .filter(|e| e.name == "Correct")
                    .count() as u32;
                if correct == 0 && self.day_number != 1 {
                    plan.skip = Some(format!("{}'s first day has passed", holder.name));
                }
                plan.cards
                    .push(self.number_card(holder, "Correct guesses", (0, 5), |_| correct));
            }
            "Fortune Teller" => {
                let demons = self.of_category(CharacterType::Demon);
                let herring = self.with_effect("Fortune Teller's Red Herring");
                if herring.is_none() {
                    plan.missing = Some("Mark the \"Fortune Teller's Red Herring\"".to_string());
                }
                let answer = |p: &PlayerState, because: &str| PickAnswer {
                    player: p.name.clone(),
                    because: because.to_string(),
                };
                let yes = demons
                    .iter()
                    .map(|p| answer(p, "Demon"))
                    .chain(herring.map(|p| answer(p, "Red herring")))
                    .collect();
                let maybe = self
                    .players
                    .iter()
                    .filter(|p| p.acts_as("Recluse") && self.is_able(p))
                    .filter(|p| herring.is_none_or(|h| h.id != p.id))
                    .map(|p| answer(p, "Recluse, who may count as a Demon"))
                    .collect();
                plan.cards.push(self.card(
                    holder,
                    "Is either of the 2 a Demon?",
                    CardContent::YesIfPicked { yes, maybe },
                ));
            }
            "Undertaker" => {
                let mut executed: Vec<&PlayerState> = self
                    .day
                    .executions
                    .iter()
                    .filter(|e| e.result == ExecutionResult::Died)
                    // Executing someone already dead isn't a death.
                    .filter(|e| self.day.deaths.contains(&e.player))
                    .filter_map(|e| self.players.iter().find(|p| p.id == e.player))
                    .collect();
                if executed.is_empty() {
                    executed.extend(self.with_effect("Died Today"));
                }
                if executed.is_empty() {
                    plan.skip = Some("Nobody died by execution today".to_string());
                } else {
                    let card = self.reveal_card(holder, "Executed today", &executed);
                    plan.cards.push(card);
                }
            }
            "Ravenkeeper" => {
                if !self.died_tonight(holder.id) {
                    plan.skip = Some(format!("{} didn't die tonight", holder.name));
                } else if let Some(target) = self.with_effect("Ravenkeeper's Target") {
                    let card = self.reveal_card(holder, "The player you chose is", &[target]);
                    plan.cards.push(card);
                } else {
                    plan.missing =
                        Some("Mark who they choose with \"Ravenkeeper's Target\"".to_string());
                }
            }
            "Spy" => plan
                .cards
                .push(self.card(holder, "The Grimoire", CardContent::Grimoire)),
            "Flowergirl" => plan.cards.push(self.card(
                holder,
                "Did a Demon vote today?",
                CardContent::YesNo {
                    value: !self.day.demon_voters.is_empty(),
                },
            )),
            "Town Crier" => {
                let unrecorded: Vec<&str> = self
                    .nominations
                    .iter()
                    .chain(&self.day.past_nominations)
                    .filter(|n| n.nominator.is_none())
                    .filter_map(|n| self.player_name(n.player))
                    .collect();
                if self.day.minion_nominators.is_empty() && !unrecorded.is_empty() {
                    plan.missing = Some(format!(
                        "Check who nominated {}: it wasn't recorded",
                        list(&unrecorded)
                    ));
                }
                plan.cards.push(self.card(
                    holder,
                    "Did a Minion nominate today?",
                    CardContent::YesNo {
                        value: !self.day.minion_nominators.is_empty(),
                    },
                ));
            }
            "Dreamer" => plan.cards.push(self.card(
                holder,
                "The player you chose is one of these",
                you_decide(
                    "Show the chosen player's character next to one of the opposite alignment.",
                ),
            )),
            "Seamstress" => plan.cards.push(self.card(
                holder,
                "Are the 2 on the same team?",
                you_decide("Nod if the 2 chosen players have the same alignment."),
            )),
            "Chambermaid" => plan.cards.push(self.card(
                holder,
                "How many of the 2 woke tonight",
                you_decide(
                    "Show how many of the 2 chosen players wake tonight because of their ability.",
                ),
            )),
            "Mathematician" => {
                let marked = self
                    .players
                    .iter()
                    .filter(|p| p.has_effect("Abnormal"))
                    .count();
                plan.cards.push(self.card(
                    holder,
                    "Abilities that worked abnormally",
                    you_decide(&format!(
                        "Show how many players' abilities worked abnormally since dawn because of \
                         another character. {marked} marked \"Abnormal\"."
                    )),
                ));
            }
            "Sage" => {
                if !self.died_tonight(holder.id) {
                    plan.skip = Some(format!("{} didn't die tonight", holder.name));
                } else {
                    plan.cards.push(self.card(
                        holder,
                        "One of these is the Demon that killed you",
                        CardContent::OneOfPlayers {
                            character: None,
                            players: names(&self.living_demons()),
                            add_players: 1,
                        },
                    ));
                }
            }
            "Evil Twin" => {
                let twin = self
                    .players
                    .iter()
                    .find(|p| p.has_effect("Twin") && p.id != holder.id);
                let Some(twin) = twin else {
                    plan.missing = Some("Mark the good player with \"Twin\"".to_string());
                    return;
                };
                plan.wake.push(twin.id);
                for (reader, other) in [(holder, twin), (twin, holder)] {
                    let mut card = self.reveal_card(holder, "Your twin", &[other]);
                    card.show_to = vec![reader.name.clone()];
                    plan.cards.push(card);
                }
            }
            "Grandmother" if self.is_first_night => match self.with_effect("Grandchild") {
                Some(child) if child.alignment != "good" => {
                    plan.missing = Some(format!(
                        "The grandchild must be good, and {} isn't",
                        child.name
                    ));
                }
                Some(child) => {
                    let card = self.reveal_card(holder, "Your grandchild", &[child]);
                    plan.cards.push(card);
                }
                None => {
                    plan.missing = Some("Mark a good player with \"Grandchild\"".to_string());
                }
            },
            "Godfather" if self.is_first_night => {
                let characters: Vec<CharacterOut> = self
                    .of_category(CharacterType::Outsider)
                    .iter()
                    .filter_map(|p| self.true_character(p).map(Character::to_out))
                    .collect();
                let content = if characters.is_empty() {
                    CardContent::NoneInPlay {
                        category: CharacterType::Outsider,
                    }
                } else {
                    CardContent::Characters { characters }
                };
                plan.cards
                    .push(self.card(holder, "Outsiders in play", content));
            }
            _ => {}
        }

        // Someone who became this Demon since dawn has yet to be told. The
        // Scarlet Woman has a step for it.
        let promoted = self.true_category(holder) == Some(CharacterType::Demon)
            && self
                .day
                .former_characters
                .iter()
                .any(|(id, was)| *id == holder.id && was != "Scarlet Woman");
        if promoted {
            plan.cards.extend(self.new_character_card(holder));
        }
    }

    fn new_character_card(&self, player: &PlayerState) -> Option<NightCard> {
        let character = self.get_character(&player.character_name)?.to_out();
        Some(self.plain_card(
            &[player],
            "You are now",
            CardContent::NewCharacter {
                character,
                alignment: Alignment::from_str(&player.alignment).unwrap_or(Alignment::Unknown),
            },
        ))
    }

    /// With fewer than 7 players the evil team isn't told who's who.
    fn too_few_for_evil_info(&self) -> Option<String> {
        let players = self.players.iter().filter(|p| !self.is_traveler(p)).count();
        (players < 7)
            .then(|| "With fewer than 7 players, the evil team isn't told who's who".to_string())
    }

    fn plan_minion_info(&self) -> Plan {
        let minions = self.of_category(CharacterType::Minion);
        let demons = self.of_category(CharacterType::Demon);
        let skip = self.too_few_for_evil_info().or_else(|| {
            minions
                .is_empty()
                .then(|| "No Minions are in play".to_string())
        });
        Plan {
            skip,
            missing: demons.is_empty().then(|| "Add a Demon".to_string()),
            cards: vec![self.plain_card(
                &minions,
                "This is your Demon",
                CardContent::MinionInfo {
                    demons: names(&demons),
                    minions: names(&minions),
                },
            )],
            ..Plan::default()
        }
    }

    fn plan_demon_info(&self) -> Plan {
        let demons = self.of_category(CharacterType::Demon);
        let lunatics: Vec<&PlayerState> = self
            .players
            .iter()
            .filter(|p| p.acting_character() == "Lunatic")
            .collect();
        let bluffs = self.get_demon_bluffs();
        let in_play: Vec<&str> = bluffs
            .iter()
            .filter(|b| {
                self.players
                    .iter()
                    .any(|p| self.true_character(p).is_some_and(|c| c.name == b.name))
            })
            .map(|b| b.name.as_str())
            .collect();
        let missing = if demons.is_empty() {
            Some("Add a Demon".to_string())
        } else if !in_play.is_empty() {
            Some(format!("Choose other bluffs: {} in play", list(&in_play)))
        } else if bluffs.len() < 3 {
            Some("Choose 3 bluffs".to_string())
        } else {
            None
        };
        Plan {
            skip: self.too_few_for_evil_info(),
            missing,
            cards: vec![self.plain_card(
                &demons,
                "Your Minions, and characters not in play",
                CardContent::DemonInfo {
                    minions: names(&self.of_category(CharacterType::Minion)),
                    bluffs: bluffs.iter().map(|b| b.to_out()).collect(),
                    lunatics: names(&lunatics),
                },
            )],
            ..Plan::default()
        }
    }

    /// The Scarlet Woman is told if they became the Demon: by a change of
    /// character, or by keeping theirs with the "Is the Demon" reminder.
    fn plan_scarlet_woman(&self, holders: &[&PlayerState]) -> Plan {
        let changed = self
            .day
            .former_characters
            .iter()
            .filter(|(_, was)| was == "Scarlet Woman")
            .find_map(|(id, _)| self.living_demons().into_iter().find(|p| p.id == *id));
        if let Some(player) = changed {
            return Plan {
                wake: vec![player.id],
                cards: self.new_character_card(player).into_iter().collect(),
                ..Plan::default()
            };
        }
        let demon = self.of_category(CharacterType::Demon).first().copied();
        if let (Some(player), Some(character)) = (
            holders.iter().find(|p| p.has_effect("Is the Demon")),
            demon.and_then(|p| self.true_character(p)),
        ) {
            let content = CardContent::NewCharacter {
                character: character.to_out(),
                alignment: Alignment::from_str(&player.alignment).unwrap_or(Alignment::Unknown),
            };
            return Plan {
                cards: vec![self.plain_card(&[player], "You are now", content)],
                ..Plan::default()
            };
        }
        Plan {
            skip: Some("The Scarlet Woman hasn't become the Demon".to_string()),
            ..Plan::default()
        }
    }

    /// "One of these 2 is the ...", from the reminders marking both players.
    fn plan_one_of_two(
        &self,
        holder: &PlayerState,
        right_mark: &str,
        wrong_mark: &str,
        category: CharacterType,
        plan: &mut Plan,
    ) {
        let (right, wrong) = (self.with_effect(right_mark), self.with_effect(wrong_mark));
        let title = "One of these 2 is the";
        if right.is_none()
            && category == CharacterType::Outsider
            && self.of_category(category).is_empty()
        {
            let registering = self
                .players
                .iter()
                .filter(|p| p.acts_as("Spy"))
                .filter_map(|p| self.misregisters(p))
                .collect();
            let content = CardContent::NoneInPlay { category };
            plan.cards
                .push(self.card_with(holder, "No Outsiders in play", content, registering));
            return;
        }
        let (Some(right), Some(wrong)) = (right, wrong) else {
            plan.missing = Some(format!("Mark \"{right_mark}\" and \"{wrong_mark}\""));
            return;
        };
        let players: Vec<String> = self
            .players
            .iter()
            .filter(|p| p.id == right.id || p.id == wrong.id)
            .map(|p| p.name.clone())
            .collect();
        let shown = self
            .true_character(right)
            .filter(|c| c.category == category);
        // Someone of another type only fits if they can register as this one.
        let registers = match category {
            CharacterType::Minion => right.acts_as("Recluse"),
            _ => right.acts_as("Spy"),
        };
        let registering: Vec<String> = self
            .misregisters(right)
            .filter(|_| registers)
            .into_iter()
            .collect();
        if shown.is_none() && registering.is_empty() && self.impairments(holder).is_empty() {
            let is = self
                .true_character(right)
                .map_or(right.character_name.as_str(), |c| c.name.as_str());
            plan.missing = Some(format!(
                "Move \"{right_mark}\": {} is the {is}, the wrong type of character",
                right.name
            ));
            return;
        }
        let content = CardContent::OneOfPlayers {
            character: shown.map(Character::to_out),
            players,
            add_players: 0,
        };
        plan.cards
            .push(self.card_with(holder, title, content, registering));
    }

    /// Places around the circle from the Demon to the closest Minion.
    fn steps_to_minion(&self) -> Option<u32> {
        let seats = |category| {
            self.players
                .iter()
                .enumerate()
                .filter(move |(_, p)| self.true_category(p) == Some(category))
                .map(|(seat, _)| seat)
                .collect::<Vec<_>>()
        };
        let minions = seats(CharacterType::Minion);
        seats(CharacterType::Demon)
            .iter()
            .flat_map(|demon| {
                minions.iter().map(|minion| {
                    let apart = demon.abs_diff(*minion);
                    apart.min(self.players.len() - apart) as u32
                })
            })
            .min()
    }
}
