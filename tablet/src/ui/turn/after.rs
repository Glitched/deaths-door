//! What a night step leads to when it ends, besides who dies: somebody becomes
//! another character, a reminder moves, or a player has to be told something.

use super::*;

/// Something that changes when a step ends. They happen in order, before any
/// deaths.
#[derive(Clone, Debug, PartialEq)]
pub enum Change {
    Become {
        who: String,
        character: String,
        evil: bool,
    },
    Side {
        who: String,
        evil: bool,
    },
    Revive(String),
    Mark {
        on: String,
        reminder: String,
        source: String,
    },
    Unmark {
        on: String,
        reminder: String,
        source: String,
    },
}

/// Somebody hears of what a step did, before the next step.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Tell {
    pub who: String,
    pub sub: String,
    /// The character named in `sub`.
    pub role: Option<String>,
    pub ask: String,
    pub face: Face,
    /// What is left to do until they were, as in "telling Pam they are the Imp".
    pub task: String,
}

/// A character somebody chooses at their step.
#[derive(Clone, Debug, PartialEq)]
pub struct Naming {
    pub label: &'static str,
    pub on: Option<String>,
    /// The step isn't done without it.
    pub needed: bool,
    pub good_only: bool,
}

/// The player whose ability a step is, whether they wake for it or not.
pub fn source<'a>(game: &'a GameStateBase, step: &NightStepOut) -> Option<&'a PlayerOut> {
    let name = &step.step.name;
    let named = |p: &&PlayerOut| p.character.name == *name || p.true_character == *name;
    let players = || game.players.iter();
    let woken = || players().filter(|p| step.wake.contains(&p.name));
    let holder = woken().find(named).or_else(|| players().find(named));
    holder.or_else(|| woken().next())
}

/// Whether the Exorcist keeps `step` from waking anyone. Only the Pukka's goes
/// on, as last night's victim still dies.
pub(super) fn is_exorcised(step: &NightStepOut) -> bool {
    step.step.name == "Pukka" && step.skip.is_none() && step.wake.is_empty()
}

/// The Po chose nobody last time, so they choose three.
pub(super) fn is_charged(game: &GameStateBase, step: &NightStepOut) -> bool {
    step.step.name == "Po" && !marked(game, step, "3 Attacks").is_empty()
}

/// The sober Goon among those chosen, if nobody chose them earlier tonight.
/// Whoever did is drunk now.
pub(super) fn goon<'a>(
    game: &'a GameStateBase,
    step: &NightStepOut,
    holder: Option<&PlayerOut>,
    picked: &[&str],
) -> Option<&'a PlayerOut> {
    let own = !["Assassin", "Barber", "Lunatic"].contains(&step.step.name.as_str());
    holder.filter(|holder| own && step.wake.contains(&holder.name))?;
    let goon = picked.iter().filter_map(|name| player(game, name));
    let mut goon =
        goon.filter(|p| p.is_alive && p.true_character == "Goon" && p.impairments.is_empty());
    let goon = goon.next()?;
    let made_drunk = game.players.iter().flat_map(|p| &p.reminders);
    let mut made_drunk =
        made_drunk.filter(|r| r.name == "Drunk" && r.source.as_ref() == Some(&goon.name));
    made_drunk.next().is_none().then_some(goon)
}

/// The nearest Townsfolk on either side of `of`, dead or alive.
fn townsfolk_beside<'a>(game: &'a GameStateBase, of: &str) -> Vec<&'a PlayerOut> {
    let players = &game.players;
    let Some(at) = players.iter().position(|p| p.name == of) else {
        return Vec::new();
    };
    let count = players.len();
    let nearest = |step: usize| {
        let mut round = (1..count).map(|i| &players[(at + i * step) % count]);
        round.find(|p| category(game, p) == Some(CharacterType::Townsfolk))
    };
    // Going backwards is the same as going almost all the way round.
    let mut beside: Vec<_> = [nearest(count - 1), nearest(1)]
        .into_iter()
        .flatten()
        .collect();
    beside.dedup_by_key(|p| p.id);
    beside
}

/// What kind of character a player really is.
pub(super) fn category(game: &GameStateBase, player: &PlayerOut) -> Option<CharacterType> {
    character(game, &player.true_character).map(|c| c.category)
}

fn is_able(player: &PlayerOut) -> bool {
    player.impairments.is_empty() && !player.status_effects.iter().any(|e| e == "No Ability")
}

fn mark(on: &PlayerOut, reminder: &str, source: &PlayerOut) -> Change {
    Change::Mark {
        on: on.name.clone(),
        reminder: reminder.into(),
        source: source.name.clone(),
    }
}

/// Their ability is used up.
pub(super) fn spend(player: &PlayerOut) -> Change {
    mark(player, "No Ability", player)
}

fn become_(who: &PlayerOut, character: &str, evil: bool) -> Change {
    Change::Become {
        who: who.name.clone(),
        character: character.into(),
        evil,
    }
}

/// `who` learns that they are somebody else now, after `asleep` closed their
/// eyes, and which side they are on if that changed.
pub(super) fn is_now(
    game: &GameStateBase,
    asleep: &str,
    who: &PlayerOut,
    character_name: &str,
    evil: bool,
) -> Option<Tell> {
    let character = character(game, character_name)?;
    let name = &who.name;
    let mut parts = now_the(character);
    if is_evil(who) != evil {
        let side = if evil { "evil" } else { "good" };
        parts.push(text(format!("and you are {side}"), 96., false, 30.));
    }
    let first = match asleep == name {
        true => String::new(),
        false => format!("Put {asleep} to sleep. "),
    };
    Some(Tell {
        who: name.clone(),
        sub: format!("Now the {character_name}"),
        role: Some(character_name.into()),
        ask: format!("{first}{name} is the {character_name} now, so wake {name} and show them."),
        face: Face::Card(parts),
        task: format!("telling {name} they are the {character_name}"),
    })
}

impl Turn {
    /// The screen on which somebody is told.
    pub fn tell(tell: &Tell) -> Self {
        Self {
            title: tell.who.clone(),
            sub: tell.sub.clone(),
            role: tell.role.clone(),
            wake: vec![tell.who.clone()],
            ask: tell.ask.clone(),
            faces: vec![tell.face.clone()],
            must_show: true,
            ..Self::default()
        }
    }

    fn name_a_character(&mut self, step: &NightStepOut, draft: &Draft) {
        let (label, needed, good_only) = match step.step.name.as_str() {
            "Courtier" => ("Makes drunk", false, false),
            "Philosopher" => ("Gains the ability of", false, true),
            "Cerenovus" => ("Mad that they are", true, true),
            "Gambler" => ("Guesses", true, false),
            "Pit-Hag" => ("Turns into", true, false),
            _ => return,
        };
        let on = draft.named.clone();
        self.waiting |= needed && on.is_none();
        self.naming = Some(Naming {
            label,
            on,
            needed,
            good_only,
        });
    }

    /// Work out what the step leads to.
    pub(super) fn follow(
        &mut self,
        game: &GameStateBase,
        step: &NightStepOut,
        holder: Option<&PlayerOut>,
        picked: &[&str],
        draft: &Draft,
    ) {
        self.poison_beside(game, step);
        self.name_a_character(step, draft);
        let Some(me) = source(game, step) else {
            return;
        };
        let my = &me.name;
        // Choosing the Goon makes them drunk before anything else.
        let goon = goon(game, step, holder, picked);
        let works = me.impairments.is_empty() && goon.is_none();
        let nothing = || format!("Nothing happens: {my} is {}.", impaired(me).to_lowercase());
        let chosen: Vec<&PlayerOut> = picked.iter().filter_map(|n| player(game, n)).collect();
        let enough = chosen.len() == Picks::of(game, step).count();
        let named = draft.named.as_deref();
        let is_in_play = |name: &str| game.players.iter().find(|p| p.true_character == name);

        match (step.step.name.as_str(), chosen.as_slice(), named) {
            ("Assassin" | "Seamstress", [_, ..], _) if enough => self.changes.push(spend(me)),
            ("Professor", [chosen], _) => {
                let townsfolk = category(game, chosen) == Some(CharacterType::Townsfolk);
                let name = &chosen.name;
                self.effect = Some(if chosen.is_alive {
                    format!("{name} is alive.")
                } else if !townsfolk {
                    format!("{name} isn’t a Townsfolk, so they stay dead.")
                } else if !works {
                    nothing()
                } else {
                    self.changes.push(Change::Revive(name.clone()));
                    format!("{name} is a Townsfolk, so they live again.")
                });
                self.changes.push(spend(me));
            }
            ("Courtier", _, Some(named)) => {
                self.record = Some(format!("the {named}"));
                self.effect = Some(match is_in_play(named) {
                    _ if !works => nothing(),
                    None => format!("The {named} isn’t in play, so nothing happens."),
                    Some(drunk) => {
                        self.changes.push(mark(drunk, "Drunk 1", me));
                        format!(
                            "{} is the {named}, and is drunk for three nights and days.",
                            drunk.name
                        )
                    }
                });
                self.changes.push(spend(me));
            }
            ("Philosopher", _, Some(named)) => {
                self.record = Some(format!("the {named}"));
                if !works {
                    self.effect = Some(nothing());
                    self.changes.push(spend(me));
                    return;
                }
                self.changes.push(become_(me, named, is_evil(me)));
                self.changes.push(mark(me, "Is the Philosopher", me));
                let mut effect = format!("{my} has the {named}’s ability from now on.");
                if let Some(other) = is_in_play(named) {
                    self.changes.push(mark(other, "Drunk", me));
                    effect += &format!(" {} is the {named}, and is drunk.", other.name);
                }
                self.effect = Some(effect);
            }
            ("Cerenovus", [mad], Some(named)) => {
                let name = &mad.name;
                self.record = Some(format!("{name} as the {named}"));
                self.tells.extend(character(game, named).map(|named| Tell {
                    who: name.clone(),
                    sub: "Chosen by the Cerenovus".into(),
                    role: Some(named.name.clone()),
                    ask: format!(
                        "Put {my} to sleep. Wake {name} and show them who they are mad that they are."
                    ),
                    task: format!("telling {name} they are mad"),
                    face: Face::Card(vec![
                        text("The Cerenovus chose you", 84., false, 0.),
                        text("You are mad that you are the", 84., false, 10.),
                        pictures(vec![named], 380., 160., 24.),
                    ]),
                }));
            }
            ("Gambler", [guessed], Some(named)) => {
                let truth = &guessed.true_character;
                let right = truth == named;
                let name = &guessed.name;
                self.record = Some(format!("{name} as the {named}"));
                let (dies, why) = match right || !works {
                    true => (false, String::new()),
                    false => {
                        let fate = attack(game, step, None, me);
                        (fate.dies, fate.why)
                    }
                };
                let so = match right {
                    true => format!("{name} is the {truth}, so {my} guessed right."),
                    false => format!("{name} is the {truth}, so {my} guessed wrong. {why}"),
                };
                self.effect = Some(so.trim_end().into());
                self.add_victim(me, dies, draft);
            }
            ("Pit-Hag", [changed], Some(named)) => {
                let name = &changed.name;
                self.record = Some(format!("{name} into the {named}"));
                self.effect = Some(if is_in_play(named).is_some() {
                    format!("The {named} is in play already, so nothing happens.")
                } else if !works {
                    nothing()
                } else {
                    let evil = is_evil(changed);
                    self.changes.push(become_(changed, named, evil));
                    self.tells.extend(is_now(game, my, changed, named, evil));
                    let demon = character(game, named);
                    match demon.is_some_and(|c| c.category == CharacterType::Demon) {
                        true => "A Demon was made, so who dies tonight is up to you.".into(),
                        false => format!("{name} becomes the {named}."),
                    }
                });
            }
            ("Barber", [a, b], _) if works => {
                let asleep = step.wake.first().unwrap_or(my);
                for (who, other) in [(a, b), (b, a)] {
                    let (role, evil) = (&other.character.name, is_evil(who));
                    self.changes.push(become_(who, role, evil));
                    self.tells.extend(is_now(game, asleep, who, role, evil));
                }
                self.effect = Some(format!("{} and {} swap characters.", a.name, b.name));
            }
            ("Snake Charmer", [demon], _)
                if category(game, demon) == Some(CharacterType::Demon) =>
            {
                let name = &demon.name;
                if !works {
                    let state = impaired(me).to_lowercase();
                    self.effect = Some(format!(
                        "{name} is the Demon, but {my} is {state}, so nothing happens."
                    ));
                    return;
                }
                let role = &demon.true_character;
                let (mine, theirs) = (is_evil(me), is_evil(demon));
                self.changes.push(become_(me, role, theirs));
                self.changes.push(become_(demon, "Snake Charmer", mine));
                // It lasts, whatever becomes of the one who charmed them.
                self.changes.push(mark(demon, "Poisoned", demon));
                self.tells.extend(is_now(game, my, me, role, theirs));
                self.tells
                    .extend(is_now(game, my, demon, "Snake Charmer", mine));
                self.effect = Some(format!(
                    "{name} is the Demon, so they swap characters and sides. {name} is poisoned."
                ));
            }
            ("Exorcist", [demon], _)
                if works && category(game, demon) == Some(CharacterType::Demon) =>
            {
                let name = &demon.name;
                self.effect = Some(format!("{name} is the Demon, so they don’t wake tonight."));
                self.tells.extend(character(game, "Exorcist").map(|exorcist| Tell {
                    who: name.clone(),
                    sub: "Chosen by the Exorcist".into(),
                    role: Some("Exorcist".into()),
                    ask: format!(
                        "Put {my} to sleep. Wake {name} to show them who the Exorcist is. They don’t act tonight."
                    ),
                    task: format!("telling {name} who the Exorcist is"),
                    face: Face::Card(vec![
                        text(my, 170., true, 0.),
                        text("is the", 84., false, 6.),
                        pictures(vec![exorcist], 300., 130., 20.),
                    ]),
                }));
            }
            ("Po", [], _) if !is_charged(game, step) => {
                self.effect = Some("If they choose nobody, they choose three next time.".into());
                self.changes.push(mark(me, "3 Attacks", me));
            }
            ("Po", [_, ..], _) if is_charged(game, step) => {
                self.changes.push(Change::Unmark {
                    on: my.clone(),
                    reminder: "3 Attacks".into(),
                    source: my.clone(),
                });
            }
            ("Fang Gu", [chosen], _) => self.jump(game, step, me, chosen, draft),
            ("Vigormortis", [chosen], _) => self.keep_ability(game, step, me, chosen),
            ("Shabaloth", ..) => {
                let last = |p: &&PlayerOut| {
                    let night = p.death.filter(|d| d.cause == DeathCause::Night);
                    !p.is_alive && night.is_some_and(|d| d.number == game.day_number)
                };
                let dead: Vec<_> = game.players.iter().filter(last).map(|p| &p.name).collect();
                if !dead.is_empty() {
                    let may = format!(
                        "If they chose {} last night, you may bring one back: hold the name, then Alive.",
                        dead.iter()
                            .map(|n| n.as_str())
                            .collect::<Vec<_>>()
                            .join(" or ")
                    );
                    self.also(may);
                }
            }
            ("Tinker", ..) => {
                self.chosen = Some(("Might die at any time".into(), my.clone()));
                let fate = attack(game, step, None, me);
                self.effect = Some(match fate.why.is_empty() {
                    true => "It is up to you.".into(),
                    false => fate.why,
                });
                self.add_victim(me, false, draft);
            }
            ("Grandmother", ..) if !game.is_first_night => {
                let child = list(&marked(game, step, "Grandchild"));
                let fate = match works {
                    true => attack(game, step, None, me),
                    false => Fate::survives(nothing()),
                };
                self.effect = Some(match fate.why.is_empty() {
                    true => format!("{my} dies too if it was the Demon who killed {child}."),
                    false => fate.why,
                });
                self.chosen = Some(("Died tonight".into(), child));
                self.add_victim(me, fate.dies, draft);
            }
            _ => {}
        }

        if let (Some(goon), Some(holder)) = (goon, holder) {
            let evil = is_evil(holder);
            self.changes.push(mark(holder, "Drunk", goon));
            let mut note = format!(
                "{} is the Goon, so {} is drunk until dusk",
                goon.name, holder.name
            );
            if is_evil(goon) != evil {
                self.changes.push(Change::Side {
                    who: goon.name.clone(),
                    evil,
                });
                let side = if evil { "evil" } else { "good" };
                note += &format!(" and {} turns {side}", goon.name);
            }
            self.also(note + ".");
        }
    }

    /// Another line on what the choice does.
    fn also(&mut self, note: String) {
        self.effect = Some(match self.effect.take() {
            Some(effect) => format!("{effect} {note}"),
            None => note,
        });
    }

    fn add_victim(&mut self, who: &PlayerOut, likely: bool, draft: &Draft) {
        if who.is_alive {
            let decided = draft.dies.iter().find(|(name, _)| *name == who.name);
            let dies = decided.map_or(likely, |(_, dies)| *dies);
            self.victims.push((who.name.clone(), dies));
        }
    }

    /// The first Outsider a Fang Gu would kill becomes the Fang Gu instead.
    fn jump(
        &mut self,
        game: &GameStateBase,
        step: &NightStepOut,
        me: &PlayerOut,
        chosen: &PlayerOut,
        draft: &Draft,
    ) {
        let mut all = game.players.iter().flat_map(|p| &p.status_effects);
        let jumped = all.any(|e| e == "Once");
        let outsider = category(game, chosen) == Some(CharacterType::Outsider);
        let killed = draft.dies.contains(&(chosen.name.clone(), true));
        if jumped || !outsider || killed || !attack(game, step, Some(me), chosen).dies {
            return;
        }
        let name = &chosen.name;
        for (victim, dies) in &mut self.victims {
            *dies &= victim != name;
        }
        self.add_victim(me, true, draft);
        self.changes.push(become_(chosen, "Fang Gu", true));
        self.changes.push(mark(chosen, "Once", chosen));
        self.tells
            .extend(is_now(game, &me.name, chosen, "Fang Gu", true));
        self.effect = Some(format!(
            "{name} is an Outsider, so they become an evil Fang Gu and {} dies instead.",
            me.name
        ));
    }

    /// A Minion the Vigormortis kills keeps their ability, and poisons a
    /// Townsfolk beside them.
    fn keep_ability(
        &mut self,
        game: &GameStateBase,
        step: &NightStepOut,
        me: &PlayerOut,
        chosen: &PlayerOut,
    ) {
        let dies = self.victims.contains(&(chosen.name.clone(), true));
        if !dies || category(game, chosen) != Some(CharacterType::Minion) {
            return;
        }
        self.changes.push(mark(chosen, "Has Ability", me));
        self.effect = Some(format!(
            "{} is a Minion, so they keep their ability.",
            chosen.name
        ));
        let beside = townsfolk_beside(game, &chosen.name);
        let can: Vec<String> = beside.iter().map(|p| p.name.clone()).collect();
        let poisoned = marked(game, step, "Poisoned");
        let on = can.iter().find(|name| poisoned.contains(&name.as_str()));
        self.waiting |= on.is_none() && !can.is_empty();
        self.marks_last = true;
        self.marks = vec![Mark {
            reminder: "Poisoned".into(),
            on: on.cloned(),
            active: on.is_none(),
            ask: format!("Tap {}", can.join(" or ")),
            can,
        }];
    }

    /// The No Dashii poisons the Townsfolk on either side, from the first night.
    fn poison_beside(&mut self, game: &GameStateBase, step: &NightStepOut) {
        if !["Dusk", "No Dashii"].contains(&step.step.name.as_str()) {
            return;
        }
        let mut players = game.players.iter();
        let Some(me) = players.find(|p| p.true_character == "No Dashii" && p.is_alive) else {
            return;
        };
        let from_me = |p: &PlayerOut| {
            let mut reminders = p.reminders.iter();
            reminders.any(|r| r.name == "Poisoned" && r.source.as_ref() == Some(&me.name))
        };
        let beside = townsfolk_beside(game, &me.name);
        let new: Vec<_> = beside.iter().filter(|p| !from_me(p)).collect();
        if new.is_empty() {
            return;
        }
        let names: Vec<&str> = new.iter().map(|p| p.name.as_str()).collect();
        let note = format!(
            "{} the nearest Townsfolk to {}, the No Dashii, so they are poisoned.",
            match names.as_slice() {
                [one] => format!("{one} is"),
                all => format!("{} are", list(all)),
            },
            me.name
        );
        for player in &beside {
            if !from_me(player) {
                self.changes.push(mark(player, "Poisoned", me));
            }
        }
        // Whoever was beside them before isn't now.
        for old in game.players.iter().filter(|p| from_me(p)) {
            if !beside.iter().any(|p| p.id == old.id) {
                self.changes.push(Change::Unmark {
                    on: old.name.clone(),
                    reminder: "Poisoned".into(),
                    source: me.name.clone(),
                });
            }
        }
        if step.step.name == "Dusk" {
            self.chosen = Some(("Poisoned".into(), list(&names)));
        }
        self.also(note);
    }

    /// Whether the player's ability works, for those nobody wakes.
    pub(super) fn warn_of_the_absent(&mut self, game: &GameStateBase, step: &NightStepOut) {
        let nobody = step.wake.is_empty() && step.step.name != "Dusk";
        let me = source(game, step).filter(|me| nobody && !is_able(me));
        if let Some(me) = me.filter(|me| !me.impairments.is_empty()) {
            let state = impaired(me).to_lowercase();
            self.warning = Some(format!("{} is {state}, so this does nothing.", me.name));
        }
    }
}
