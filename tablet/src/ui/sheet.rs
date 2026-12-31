//! One player, opened by holding their name: what they can do, how they are,
//! and what they have been told. By day it shows nothing secret.

use std::collections::HashSet;

use deaths_door::character_type::CharacterType;
use deaths_door::game_state::Phase;
use deaths_door::player::PlayerOut;
use deaths_door::routes::game::GameStateBase;
use deaths_door::scripts::get_script_by_name;
use deaths_door::status_effect::{Expiry, PlayerId};
use gpui::{Context, Div, FontWeight, StatefulInteractiveElement, Window, div, prelude::*, rgba};

use super::characters::Cell;
use super::circle;
use super::compose::Compose;
use super::field::Field;
use super::motion::LIGHT;
use super::night::sets_up;
use super::play::{Over, Shot};
use super::theme::{
    self, BRIGHT, EVIL, GOLD, MUTED, TEXT, WARNING, WHITE, fit, fit_label, headline, in_rows,
    label, line, prose, u,
};
use super::today::{Page, known_alive};
use super::turn::{self, Edit, brief, polish, short};
use super::{Act, App};

/// They are told they are something else.
pub const UNAWARE: [&str; 2] = ["Drunk", "Lunatic"];
/// How many reminders are offered before the rest are asked for.
const LIKELY: usize = 6;
const CELL: Cell = Cell {
    width: 114.,
    height: 108.,
    icon: 50.,
    text: 16.,
};

/// What is on the right in place of an open sheet.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Leaf {
    #[default]
    Nothing,
    /// Characters, to make them one of these.
    Change,
    /// They are this, the Drunk or the Lunatic. What do they believe?
    Believes(String),
    /// Every reminder on the script.
    Reminders,
    /// What they are called and where they sit.
    Seat,
}

/// A new name for a player, while it is typed.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Rename {
    pub field: Field,
    pub problem: Option<String>,
}

impl App {
    /// A player's name is being changed on their sheet.
    pub(super) fn renames(&self) -> bool {
        let game = self.game().filter(|_| !self.leaving);
        game.is_some_and(|game| game.leaf == Leaf::Seat && matches!(game.over, Over::Sheet(_)))
    }

    /// `shot` when they say they are the Slayer.
    pub(super) fn render_sheet(
        &mut self,
        game: &GameStateBase,
        id: PlayerId,
        shot: Option<&Shot>,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let Some((seat, player)) = game.players.iter().enumerate().find(|(_, p)| p.id == id) else {
            return div();
        };
        let night = game.phase == Phase::Night;
        let mut seats = if night {
            self.seats(game, cx)
        } else {
            self.town(game)
        };
        for (i, shown) in seats.iter_mut().enumerate() {
            let id = game.players[i].id;
            shown.lit = i == seat;
            shown.chosen = shot.is_some_and(|shot| shot.to == Some(id));
            if shot.is_none() {
                // From here a tap opens another player's sheet.
                shown.act = Some(Act::Sheet(id));
            }
        }
        let layout = self.beside_sheet(seats.len());
        let hand = layout.point_at(seat, seats.len(), &player.name, window);
        let hand = self.point(layout, hand.filter(|_| night));
        let alive = game.players.iter();
        let alive = alive.filter(|p| {
            if night {
                p.is_alive
            } else {
                known_alive(game, p)
            }
        });
        let alive = format!("{} alive", alive.count());
        let name = if night {
            format!("Night {}", game.day_number + 1)
        } else {
            format!("Day {}", game.day_number)
        };
        let left = div()
            .relative()
            .w(u(620.))
            .h_full()
            .flex_none()
            .child(self.circle(layout, seats, window))
            .children(hand)
            .child(circle::middle(layout, name, alive));

        let right = div()
            .flex_1()
            .min_h_0()
            .pt(u(4.))
            .pl(u(20.))
            .pr(u(32.))
            .flex()
            .flex_col()
            .gap(u(26.));
        let leaf = self.game().map(|play| play.leaf.clone());
        let leaf = leaf.filter(|leaf| shot.is_none() && *leaf != Leaf::Nothing);
        let right = match (shot, &leaf) {
            (Some(shot), _) => self.render_shot(game, player, shot, right, window),
            (_, Some(leaf)) => self.render_aside(game, player, leaf, right, window, cx),
            _ => self.render_player(game, player, night, right, window),
        };
        let buttons = match (shot, leaf) {
            (Some(shot), _) => self.shot_buttons(game, shot, window, cx),
            (_, Some(leaf)) => {
                let text = match leaf {
                    Leaf::Reminders | Leaf::Seat => format!("Back to {}", player.name),
                    _ => format!("Keep {} as they are", player.name),
                };
                let size = fit(&text, 30., 420., window);
                let back = self.button(Act::Leaf(leaf)).w(u(468.)).h(u(124.));
                let text = line(text, size, WHITE).font_weight(FontWeight::MEDIUM);
                div().flex().justify_end().child(back.child(text))
            }
            _ => {
                let main = self.main_button(Act::CloseSheet, "Done", String::new(), true, 30.);
                let card = night.then(|| {
                    let card = self.button(Act::Compose(Compose::new(game, id)));
                    card.w(u(228.))
                        .h(u(92.))
                        .child(line("Show a card", 21., TEXT))
                });
                div()
                    .h(u(124.))
                    .pl(u(20.))
                    .flex()
                    .justify_between()
                    .child(div().children(card))
                    .child(main.max_w(u(468.)))
            }
        };
        // It comes in as the circle makes room, once there is some.
        let aside = self.motion.at("aside").unwrap_or(1.);
        let room = ((aside - 0.55) / 0.4).clamp(0., 1.);
        let about = format!("{id} {:?}", self.game().map(|play| &play.leaf));
        let new = self.motion.is_new("sheet", "");
        let turned = self.motion.enter_unless(new, "leaf", about, LIGHT);
        div().size_full().flex().child(left).child(
            div()
                .relative()
                .left(u(70. * (1. - aside)))
                .opacity(room * turned)
                .flex_1()
                .min_w_0()
                .h_full()
                .flex()
                .flex_col()
                .child(right.id("sheet").overflow_y_scroll())
                .child(buttons.flex_none()),
        )
    }

    fn render_player(
        &self,
        game: &GameStateBase,
        player: &PlayerOut,
        night: bool,
        right: Div,
        window: &Window,
    ) -> Div {
        let toggle = |act: Act, text: &'static str, on: bool| {
            let color = if on { GOLD } else { 0xc9aeab };
            let ring = self.ring(&format!("{} {text}", player.id), on);
            self.button(act).w(u(110.)).h(u(64.)).child(
                line(text, 22., color).relative().children(
                    ring.map(|ring| ring.left(u(-17.)).right(u(-17.)).top(u(-5.)).h(u(40.))),
                ),
            )
        };
        // By day a death that isn't announced yet stays off it.
        let alive = if night {
            player.is_alive
        } else {
            known_alive(game, player)
        };
        let life = div()
            .flex()
            .gap(u(4.))
            .child(toggle(Act::Alive(true), "Alive", alive))
            .child(toggle(Act::Alive(false), "Dead", !alive));
        let vote = (!alive).then(|| {
            let text = if player.has_used_dead_vote {
                "Dead, no vote"
            } else {
                "Dead, 1 vote"
            };
            let vote = self.button(Act::DeadVote).h(u(64.)).px(u(22.));
            vote.child(label(text, 20., WHITE))
        });
        let evil = turn::is_evil(player);
        let open = night || self.peeking();
        let sides = open.then(|| {
            div()
                .flex()
                .gap(u(4.))
                .child(toggle(Act::Evil(false), "Good", !evil))
                .child(toggle(Act::Evil(true), "Evil", evil))
        });
        let role = open.then(|| {
            let role = if player.true_character != player.character.name {
                format!(
                    "{}, thinks they are the {}",
                    player.true_character, player.character.name
                )
            } else {
                polish(&player.true_character)
            };
            line(role, 24., if evil { EVIL } else { MUTED })
        });
        let truth = turn::character(game, &player.true_character);
        let ability = truth.map_or(player.character.description.clone(), |c| c.description);
        let ability = open.then(|| prose(polish(&ability), 26., BRIGHT));
        // Travelers stay what they are.
        let change = open && player.character.category != CharacterType::Traveler;
        let change = change.then(|| {
            let change = self.small_button(Act::Leaf(Leaf::Change), "Change character");
            change.absolute().right_0().top(u(68.))
        });
        let seat = self.small_button(Act::Leaf(Leaf::Seat), "Name or seat");
        let seat = seat.absolute().right_0().top(u(8.));
        let name = headline(player.name.clone(), fit(&player.name, 92., 470., window));
        // The role has a line of its own, so nothing moves when it shows.
        let title = div().relative().flex_none().h(u(128.));
        let title = title
            .child(name)
            .children(role)
            .child(seat)
            .children(change);
        let about = div()
            .flex()
            .gap(u(20.))
            .child(life)
            .children(sides)
            .children(vote);
        let seems = (open && player.secretly_alive && !player.is_alive).then(|| {
            prose(
                "They only seem dead. Press Dead again if they really die.",
                24.,
                WARNING,
            )
        });
        let actions = (!night).then(|| {
            let shown = self.peeking();
            let (peek, note) = if shown {
                ("Hide now", "Hides by itself in a few seconds")
            } else {
                ("Show character", "Shows for 10 seconds")
            };
            let color = if shown { GOLD } else { WHITE };
            div()
                .flex()
                .gap(u(12.))
                .child(self.button(Act::Shoot).flex_1().h(u(92.)).child(line(
                    "Slayer shot",
                    26.,
                    WHITE,
                )))
                .child(
                    self.option(Act::Peek, shown)
                        .flex_1()
                        .flex_col()
                        .h(u(92.))
                        .child(line(peek, 26., color))
                        .child(label(note, 18., if shown { GOLD } else { 0xc9aeab })),
                )
        });
        let secret = open.then(|| self.render_reminders(game, player));
        let told = open.then(|| self.render_told(player));
        if night {
            let right = right.child(title).children(ability).child(about);
            right.children(seems)
        } else {
            let right = right.child(title).child(about).children(actions);
            right.children(ability).children(seems)
        }
        .children(secret)
        .children(told)
    }

    /// Someone shoots. It looks the same whether or not they are the Slayer.
    fn render_shot(
        &self,
        game: &GameStateBase,
        by: &PlayerOut,
        shot: &Shot,
        right: Div,
        window: &Window,
    ) -> Div {
        let title = headline(by.name.clone(), fit(&by.name, 92., 640., window));
        let title = div()
            .flex_none()
            .h(u(128.))
            .child(
                div()
                    .flex()
                    .justify_between()
                    .items_center()
                    .child(title)
                    // It is recorded now, so cancelling is no longer enough.
                    .children(shot.told.then(|| self.small_button(Act::Undo, "Undo"))),
            )
            .child(line("Slayer shot", 24., MUTED));
        let to = game.players.iter().find(|p| Some(p.id) == shot.to);
        let Some(to) = to else {
            return right
                .child(title)
                .child(prose("Tap the player they shoot.", 26., BRIGHT));
        };
        let kills = shot.kills(game);
        let whom = if to.id == by.id {
            "themself"
        } else {
            to.name.as_str()
        };
        let result = match (shot.told, kills) {
            (true, _) => format!("{} is dead", to.name),
            (_, true) => "They die".into(),
            _ => "Nothing happens".into(),
        };
        // The dead can't die again.
        let turn = (!shot.told && to.is_alive).then(|| {
            let text = if kills {
                "Nothing happens instead"
            } else {
                "They die instead"
            };
            div().flex().child(
                self.button(Act::TurnShot)
                    .h(u(60.))
                    .px(u(20.))
                    .child(line(text, 21., TEXT)),
            )
        });
        let size = fit(&result, 64., 640., window);
        right
            .child(title)
            .child(
                div()
                    .child(prose(format!("{} shoots {whom}.", by.name), 26., BRIGHT))
                    .child(line(result, size, WHITE).mt(u(6.))),
            )
            .children(turn)
    }

    fn shot_buttons(
        &mut self,
        game: &GameStateBase,
        shot: &Shot,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Div {
        if shot.to.is_none() {
            self.mean("choosing".into(), cx);
            return div()
                .flex()
                .child(self.side_button(Act::CloseSheet, "Cancel"))
                .child(div().flex_1())
                .child(self.idle_button("Choose a player").w(u(468.)));
        }
        if shot.told
            && let Some(ending) = self.ending_buttons(game, Page::Town, window, cx)
        {
            return ending;
        }
        let text = if shot.kills(game) && !shot.told {
            "Announce the death"
        } else {
            "Back to the day"
        };
        self.mean(text.into(), cx);
        let cancel = (!shot.told).then(|| self.side_button(Act::CloseSheet, "Cancel"));
        let main = self.main_button(Act::Main, text, String::new(), true, 30.);
        div()
            .flex()
            .children(cancel)
            .child(div().flex_1())
            .child(div().w(u(468.)).flex().child(main))
    }

    fn render_reminders(&self, game: &GameStateBase, player: &PlayerOut) -> Div {
        // Where each one on them comes from, and when it ends.
        let about = player.reminders.iter().filter_map(|r| {
            let from = r.source.as_ref().filter(|s| **s != player.name)?;
            let until = match r.expires {
                Some(Expiry::Dusk) => " until dusk",
                Some(Expiry::Dawn) => " until dawn",
                None => "",
            };
            let about = format!("{} by {from}{until}", brief(&r.name));
            Some(label(about, 18., theme::effect(&r.name)))
        });
        let chips = likely(game, player).into_iter().map(|name| {
            let on = player.status_effects.contains(&name);
            self.effect(&name, brief(&name), 20., on)
                .h(u(60.))
                .px(u(15.))
        });
        let chips: Vec<Div> = chips.collect();
        let more = self.button(Act::Leaf(Leaf::Reminders)).h(u(60.));
        let more = more.px(u(15.)).child(label("More", 20., TEXT).underline());
        div()
            .flex_none()
            .flex()
            .flex_col()
            .gap(u(10.))
            .child(
                div()
                    .flex()
                    .gap(u(20.))
                    .child(label("Reminders", 18., MUTED))
                    .children(about),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(u(10.))
                    .children(chips)
                    .child(more),
            )
    }

    /// What they did and learned on earlier nights and tonight, latest first.
    fn render_told(&self, player: &PlayerOut) -> Div {
        let play = self.game().expect("it is being shown");
        let rows: Vec<Div> = match &play.story {
            Some(story) => {
                let theirs = story.of(player.id).into_iter();
                theirs
                    .map(|(night, thing)| {
                        let text = thing.without(&player.name);
                        div()
                            .flex()
                            .child(label(night, 20., MUTED).w(u(100.)).line_height(u(33.)))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .child(prose(text, 24., WHITE).line_height(u(33.)))
                                    .children(thing.note.map(|note| label(note, 19., WARNING))),
                            )
                    })
                    .collect()
            }
            None => Vec::new(),
        };
        let nothing = match (&play.unread, &play.story) {
            _ if !rows.is_empty() => None,
            (Some(_), _) => Some("This can’t be read right now."),
            (None, None) => None,
            _ => Some("Nothing so far."),
        };
        div()
            .flex_none()
            .flex()
            .flex_col()
            .gap(u(10.))
            .child(label("What they chose or learned", 18., MUTED))
            .children(rows)
            .children(nothing.map(|nothing| line(nothing, 24., BRIGHT)))
    }

    /// A button that puts a reminder on the player or takes it off, lit in the
    /// reminder's colour while they have it.
    fn effect(&self, reminder: &str, text: String, size: f32, on: bool) -> Div {
        let color = theme::effect(reminder);
        self.button(Act::Reminder(reminder.into()))
            .when(on, |b| b.bg(rgba(color << 8 | 0x38)))
            .child(label(text, size, if on { color } else { TEXT }).line_height(u(size * 1.3)))
    }

    /// Characters or reminders to choose from.
    fn render_aside(
        &mut self,
        game: &GameStateBase,
        player: &PlayerOut,
        leaf: &Leaf,
        right: Div,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let name = headline(player.name.clone(), fit(&player.name, 92., 640., window));
        let right = right.gap(u(18.)).child(name);
        let say = |text: String| prose(text, 24., BRIGHT);
        let (ask, some) = match leaf {
            Leaf::Reminders => {
                let right = right.child(say("All reminders".into()));
                return right.child(self.render_all_reminders(game, player, window));
            }
            Leaf::Seat => return right.child(self.render_place(game, player, window, cx)),
            Leaf::Believes(role) => {
                let kind = match role.as_str() {
                    "Lunatic" => CharacterType::Demon,
                    _ => CharacterType::Townsfolk,
                };
                let ask = format!(
                    "{} is the {role}. Which {kind_name} do they think they are?",
                    player.name,
                    kind_name = if role == "Lunatic" {
                        "Demon"
                    } else {
                        "Townsfolk"
                    },
                );
                (ask, Some(kind))
            }
            _ => (
                format!("Pick a character. Only {} changes.", player.name),
                None,
            ),
        };
        let all = turn::characters(game, Edit::Character);
        let all = all
            .into_iter()
            .filter(|c| some.as_ref().is_none_or(|kind| c.category == *kind));
        let cells: Vec<Div> = all
            .map(|character| {
                let name = &character.name;
                let on = match some {
                    Some(_) => player.character.name == *name,
                    None => player.true_character == *name,
                };
                let holders = game.players.iter().filter(|p| p.true_character == *name);
                let holders: Vec<&str> = holders.map(|p| p.name.as_str()).collect();
                let under = match holders.as_slice() {
                    [] => None,
                    [only] => Some(only.to_string()),
                    many => Some(format!("{} players", many.len())),
                };
                let act = Act::Become(name.clone());
                let cell = self.character_cell(&character, act, on, CELL, window, cx);
                cell.children(under.map(|under| {
                    let size = fit_label(&under, 15., CELL.width - 8., window);
                    label(under, size, WHITE).mt(u(5.)).line_height(u(20.))
                }))
            })
            .collect();
        let grid = div().flex().flex_col().gap(u(8.));
        let grid = grid.children(in_rows(6, cells));
        right.child(say(ask)).child(grid)
    }

    /// What they are called, whom they sit between, and the way out.
    fn render_place(
        &self,
        game: &GameStateBase,
        player: &PlayerOut,
        window: &Window,
        cx: &Context<Self>,
    ) -> Div {
        let rename = &self.game().expect("it is being shown").rename;
        let names: Vec<&str> = game.players.iter().map(|p| p.name.as_str()).collect();
        let count = names.len();
        let seat = names.iter().position(|n| *n == player.name).unwrap_or(0);
        let (before, after) = (names[(seat + count - 1) % count], names[(seat + 1) % count]);
        let enter = self.button(Act::Rename).w(u(120.)).h(u(72.));
        let (say, color) = match &rename.problem {
            Some(problem) => (problem.clone(), WARNING),
            None => ("Name".into(), MUTED),
        };
        let field = self.render_field(&rename.field, Act::Name, "Name".into(), 508., window, cx);
        let name = div().child(label(say, 18., color).mb(u(6.))).child(
            div()
                .flex()
                .gap(u(12.))
                .child(field)
                .child(enter.child(line("Save", 23., WHITE))),
        );
        let along = |by: isize, past: &str| {
            let text = format!("Move past {past}");
            let size = fit(&text, 23., 290., window);
            let button = self.button(Act::Along(by)).w(u(314.)).h(u(76.));
            button.child(line(text, size, WHITE))
        };
        let seats = div()
            .child(label("Seat", 18., MUTED))
            .child(prose(format!("Between {before} and {after}"), 26., BRIGHT))
            .child(
                div()
                    .mt(u(12.))
                    .flex()
                    .gap(u(12.))
                    .child(along(-1, before))
                    .child(along(1, after)),
            );
        let remove = self.button(Act::RemovePlayer).h(u(60.)).px(u(20.));
        let remove = remove.child(line("Remove from the game", 21., TEXT));
        div()
            .flex()
            .flex_col()
            .gap(u(34.))
            .child(name)
            .child(seats)
            .child(div().flex().child(remove))
    }

    fn render_all_reminders(
        &self,
        game: &GameStateBase,
        player: &PlayerOut,
        window: &Window,
    ) -> Div {
        let all = every_reminder(game).into_iter().map(|(name, from)| {
            let on = player.status_effects.contains(&name);
            let text = short(&name);
            let size = fit_label(&text, 20., 206., window);
            let from_size = fit_label(&from, 16., 206., window);
            self.effect(&name, text, size, on)
                .flex_col()
                .w(u(221.))
                .h(u(64.))
                .child(label(from, from_size, MUTED).line_height(u(21.)))
        });
        let rows = in_rows(3, all.collect());
        let rows = rows.into_iter().map(|row| row.gap(u(8.)));
        div().flex().flex_col().gap(u(8.)).children(rows)
    }
}

/// Those on them, then those most often needed by the characters in play.
fn likely(game: &GameStateBase, player: &PlayerOut) -> Vec<String> {
    let mut names: Vec<&String> = game.status_effects.iter().map(|e| &e.name).collect();
    names.retain(|name| !unhelpful(name) && !sets_up(name));
    // What changes someone's ability matters to most of the others.
    let common =
        |name: &String| ["Poisoned", "Drunk", "Safe", "No Ability"].contains(&name.as_str());
    names.sort_by_key(|name| !common(name));
    let on = player.status_effects.iter().filter(|name| !unhelpful(name));
    let on: Vec<&String> = on.collect();
    let mut all = on.clone();
    all.extend(names);
    let mut seen = HashSet::new();
    all.retain(|name| seen.insert(*name));
    all.truncate(on.len().max(LIKELY));
    all.into_iter().cloned().collect()
}

/// Every reminder of the script and of the travelers here, with its character.
fn every_reminder(game: &GameStateBase) -> Vec<(String, String)> {
    let Some(script) = get_script_by_name(&game.script_name) else {
        return Vec::new();
    };
    let here = |name: &str| game.players.iter().any(|p| p.character.name == name);
    let travelers = script.travelers.iter().filter(|t| here(&t.name));
    let mut all: Vec<(String, Vec<&str>)> = Vec::new();
    for character in script.characters.iter().chain(travelers) {
        let theirs = &character.status_effects;
        for effect in theirs.iter().chain(&character.global_status_effects) {
            let known = all.iter_mut().find(|(name, _)| name == effect);
            match known {
                Some((_, from)) if from.contains(&character.name.as_str()) => {}
                Some((_, from)) => from.push(&character.name),
                None if unhelpful(effect) => {}
                None => all.push((effect.clone(), vec![&character.name])),
            }
        }
    }
    let from = |from: Vec<&str>| match from.as_slice() {
        [first, _, _, ..] => format!("{first} and {} others", from.len() - 1),
        few => few.join(", "),
    };
    all.into_iter().map(|(name, by)| (name, from(by))).collect()
}

/// These have a control of their own on the sheet.
fn unhelpful(reminder: &str) -> bool {
    ["Dead", "Is the Drunk", "Is the Lunatic"].contains(&reminder)
}
