//! The night: the circle on the left, and on the right who to wake, what they
//! choose, and what to tell them.

use std::sync::Arc;

use deaths_door::character::CharacterOut;
use deaths_door::game_state::Phase;
use deaths_door::player::PlayerOut;
use deaths_door::routes::game::GameStateBase;
use gpui::{
    Context, Div, IntoElement, RenderImage, StatefulInteractiveElement, Window, div, point,
    prelude::*, px, rgb,
};

use super::characters::Cell;
use super::circle::{self, Layout, Seat};
use super::icons::{Scale, Tone};
use super::marks::{self, Pointing};
use super::motion::{ARRIVE, HAND, ROOM, arriving};
use super::play::{Over, Place};
use super::theme::{
    self, BRIGHT, BUTTON_OFF, GOLD, MUTED, RED, SIDE, SPENT, TEXT, WARNING, WHITE, fit, fit_label,
    headline, in_rows, label, line, prose, title, u,
};
use super::turn::{self, Edit, Turn, list, picked, polish, short};
use super::{Act, App};

impl App {
    pub(super) fn icon(
        &mut self,
        file: &str,
        tone: Tone,
        scale: Scale,
        cx: &mut Context<Self>,
    ) -> Option<Arc<RenderImage>> {
        self.icons.get(file, tone, scale, cx)
    }

    pub(super) fn render_game(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let Some(game) = self.game() else {
            return div();
        };
        let (over, state) = (game.over.clone(), game.state.clone());
        let Some(state) = state.filter(|_| over != Over::Tv) else {
            return self.render_tv(window);
        };
        if game.setup().is_some() && over == Over::Nothing {
            return self.render_setup(&state, window, cx);
        }
        if state.base.players.is_empty() {
            return self.render_tv(window);
        }
        let base = &state.base;
        if self.game().is_some_and(|game| game.rewind.is_some()) && over == Over::Nothing {
            let rewind = self.render_rewind(base, window, cx);
            return rewind.relative().children(self.render_lost());
        }
        if base.winner.is_some() {
            let ending = self.render_ending(base, window, cx);
            return ending.children(self.render_lost());
        }
        match over {
            Over::Card(face) => return self.render_card(&face, window, cx),
            Over::Asleep => {
                let game = self.game().expect("it is being shown");
                let (wake, more) = match &game.own_card {
                    Some((to, _)) => (vec![to.clone()], false),
                    None => {
                        let turn = game.turn(base);
                        let more = turn.next_face(&game.current_draft(base)).is_some();
                        (turn.wake, more)
                    }
                };
                self.mean("asleep".into(), cx);
                return self.render_asleep(&wake, more, window);
            }
            Over::Sheet(player) => {
                let sheet = self.render_sheet(base, player, None, window, cx);
                return sheet.relative().children(self.render_trouble(window));
            }
            Over::Characters(about) => {
                let page = self.render_characters(base, about.as_deref(), window, cx);
                return page.relative().children(self.render_lost());
            }
            Over::Compose(card) => {
                let compose = self.render_compose(base, &card, window, cx);
                return compose.relative().children(self.render_lost());
            }
            Over::Shot(shot) => {
                let sheet = self.render_sheet(base, shot.by, Some(&shot), window, cx);
                return sheet.relative().children(self.render_trouble(window));
            }
            _ => {}
        }
        let screen = if base.phase == Phase::Day {
            self.render_day(&state, window, cx)
        } else {
            self.render_night(base, window, cx)
        };
        let rule = match over {
            Over::Rule(name, near) if base.phase == Phase::Night => {
                let character = turn::character(base, &name);
                character.map(|c| self.render_rule(&c, near, Act::CloseSheet, window, cx))
            }
            _ => None,
        };
        div()
            .size_full()
            .relative()
            .child(screen)
            .children(rule)
            .children(self.render_lost())
    }

    pub(super) fn mean(&mut self, meaning: String, cx: &Context<Self>) {
        let now = cx.background_executor().now();
        if let Some(game) = self.game_mut() {
            game.means(meaning, now);
        }
    }

    /// Everyone as the storyteller sees them at night.
    pub(super) fn seats(&mut self, game: &GameStateBase, cx: &mut Context<Self>) -> Vec<Seat> {
        let players = game.players.iter();
        players
            .map(|player| {
                let evil = turn::is_evil(player);
                let truth = turn::character(game, &player.true_character);
                let icon = truth.map_or(player.character.icon_path.clone(), |c| c.icon_path);
                let tone = if evil { Tone::Evil } else { Tone::Bone };
                let act = Act::Seat(player.id);
                Seat {
                    name: player.name.clone(),
                    character: Some(polish(&player.true_character)),
                    icon: self.icon(&icon, tone, Scale::Seat, cx),
                    evil,
                    note: died(game, player).unwrap_or_default().into(),
                    effects: effects(player),
                    dead: !player.is_alive,
                    pressed: self.pressed(&act),
                    act: Some(act),
                    ..Seat::default()
                }
            })
            .collect()
    }

    fn render_night(
        &mut self,
        game: &GameStateBase,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let play = self.game().expect("it is being shown");
        let turn = play.turn(game);
        let draft = play.current_draft(game);
        let editing = match play.over {
            Over::Edit(edit) if turn.edit == Some(edit) => Some(edit),
            Over::Edit(Edit::Name) if turn.naming.is_some() => Some(Edit::Name),
            _ => None,
        };
        let at_step = play.place == Place::Step;
        let step = play.step(game).filter(|_| at_step);
        let asleep = step.is_some_and(|s| s.step.name == "Dusk");
        let chosen: Vec<String> = step.map_or(Vec::new(), |step| {
            let mut chosen = picked(game, step, &draft);
            if step.step.choose == 0 {
                chosen.extend(turn.marks.iter().filter_map(|m| m.on.as_deref()));
            }
            chosen.extend(turn.instead.iter().filter_map(|i| i.on.as_deref()));
            chosen.iter().map(|n| n.to_string()).collect()
        });

        let left = match editing {
            Some(edit) => self.render_choices(game, edit, &turn, window, cx),
            None => {
                let mut seats = self.seats(game, cx);
                for seat in &mut seats {
                    if asleep {
                        // The room is still settling, so nothing secret shows.
                        *seat = Seat {
                            name: std::mem::take(&mut seat.name),
                            dead: seat.dead,
                            ..Seat::default()
                        };
                    }
                    seat.lit = turn.wake.contains(&seat.name);
                    seat.chosen = chosen.contains(&seat.name);
                    seat.barred = !turn.takes(&seat.name);
                    seat.pressed &= !seat.barred;
                }
                let layout = self.stage(seats.len());
                let pointing = match turn.wake.as_slice() {
                    [only] => {
                        let seat = game.players.iter().position(|p| p.name == *only);
                        seat.and_then(|seat| layout.point_at(seat, seats.len(), only, window))
                    }
                    _ => None,
                };
                let hand = self.point(layout, pointing);
                let night = format!("Night {}", game.day_number + 1);
                let alive = format!("{} alive", game.living_player_count);
                let hint = (game.is_first_night && !asleep && draft == turn::Draft::default())
                    .then(|| {
                        label("Hold a name for their sheet", 18., MUTED)
                            .absolute()
                            .left(u(26.))
                            .bottom(u(18.))
                    });
                div()
                    .child(self.circle(layout, seats, window))
                    .children(hand)
                    .child(circle::middle(layout, night, alive))
                    .children(hint)
            }
        };

        let row = self.render_row(game, cx);
        let side = self.render_turn(&turn, editing, window, cx);
        let buttons = self.render_buttons(game, &turn, &draft, window, cx);
        self.frame(row, left, side, buttons)
    }

    /// The hand, swinging round the circle from wherever it is now. It reaches
    /// out when there is somewhere to point, and fades where it is when not.
    pub(super) fn point(&self, layout: Layout, to: Option<Pointing>) -> Option<Div> {
        let out = self.motion.fade("hand", "", to.is_some(), ARRIVE);
        let last = || {
            Some(Pointing {
                angle: self.motion.last("hand angle")?,
                reach: self.motion.last("hand reach")?,
                size: self.motion.last("hand size")?,
            })
        };
        let to = to.or_else(last).filter(|_| out > 0.)?;
        let length = HAND.to_within(0.1);
        let at = Pointing {
            angle: self.motion.follow_angle("hand angle", "", to.angle, HAND),
            reach: self.motion.follow("hand reach", "", to.reach, length) - 30. * (1. - out),
            size: self.motion.follow("hand size", "", to.size, HAND),
        };
        let hand = marks::hand(layout.centre, at).size_full();
        Some(div().absolute().inset_0().opacity(out).child(hand))
    }

    /// Tonight's order, with where we are.
    fn render_row(&mut self, game: &GameStateBase, cx: &mut Context<Self>) -> Div {
        struct Stop {
            text: String,
            act: Act,
            now: bool,
        }
        let play = self.game().expect("it is being shown");
        let mut stops = Vec::new();
        for step in play.row_steps(game) {
            let name = &step.step.name;
            if name == "Dawn" {
                continue;
            }
            let here = play.place == Place::Step && *name == game.current_night_step;
            stops.push(Stop {
                text: turn::label(step, &play.draft(step)),
                act: Act::Go(name.clone()),
                now: here,
            });
            for (at, tell) in play.tells(name).iter().enumerate() {
                stops.push(Stop {
                    text: tell.who.clone(),
                    act: Act::Tell(name.clone(), at),
                    now: play.place == Place::Tell(name.clone(), at),
                });
            }
        }
        let dawn = play.place == Place::Dawn || game.current_night_step == "Dawn";
        stops.push(Stop {
            text: "Dawn".into(),
            act: Act::Dawn,
            now: dawn,
        });
        let at = stops.iter().position(|s| s.now).unwrap_or(0);
        if play.row_at != Some(at)
            && let Some(play) = self.game_mut()
        {
            play.row_at = Some(at);
            play.row_to = play.row_for(at, stops.len());
        }
        let play = self.game().expect("it is being shown");
        if let Some(to) = play.row_to {
            let here = f32::from(play.row.offset().x);
            let at = self
                .motion
                .follow_from("row", "", here, to, ROOM.to_within(0.5));
            play.row.set_offset(point(px(at), px(0.)));
            // Then it is left to whoever scrolls it.
            if at == to
                && let Some(play) = self.game_mut()
            {
                play.row_to = None;
            }
        }
        let play = self.game().expect("it is being shown");
        let (row, calm) = (play.row.clone(), play.failed.is_none());
        let stops = stops.into_iter().enumerate().map(|(i, stop)| {
            let color = match (stop.now, i < at) {
                (true, _) => WHITE,
                (_, true) => SPENT,
                _ => 0xe3cbc8,
            };
            let act = stop.act;
            // A click rather than a press, as this row also scrolls.
            div()
                .id(("step", i))
                .relative()
                .flex_none()
                .h(u(56.))
                .min_w(u(56.))
                .px(u(12.))
                .flex()
                .items_center()
                .justify_center()
                .on_click(cx.listener(move |app, _, _, cx| app.act(act.clone(), cx)))
                .child(line(stop.text, if stop.now { 26. } else { 19. }, color))
                .children(
                    self.underline(&format!("step {i}"), stop.now, RED)
                        .map(|line| line.left(u(10.)).right(u(10.)).bottom(u(4.)).h(u(7.))),
                )
        });
        div()
            .h(u(72.))
            .pl(u(14.))
            .pr(u(32.))
            .flex()
            .items_center()
            .child(
                div()
                    .id("steps")
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .items_center()
                    .overflow_x_scroll()
                    .track_scroll(&row)
                    .children(stops),
            )
            // What went wrong needs its room.
            .children(calm.then(|| {
                let fix = self.small_button(Act::FixMistake, "Fix a mistake");
                fix.ml(u(24.)).mr(u(-14.))
            }))
            .child(self.render_corner())
    }

    /// What went wrong, at the top right.
    pub(super) fn render_failed(&self) -> Option<Div> {
        let failed = self.game()?.failed.as_ref()?;
        Some(
            corner()
                .child(
                    div()
                        .mr(u(20.))
                        .flex()
                        .flex_col()
                        .child(line(format!("{} did not work", failed.what), 21., WARNING))
                        .child(label(failed.why.clone(), 17., TEXT)),
                )
                .child(self.small_button(Act::TryAgain, "Try again"))
                .child(self.small_button(Act::CloseError, "Close")),
        )
    }

    /// What is always at the top right, or what went wrong.
    pub(super) fn render_corner(&self) -> Div {
        if let Some(failed) = self.render_failed() {
            return failed;
        }
        let game = self.game().expect("it is being shown");
        let undo = self.small_button(Act::Undo, "Undo");
        let undo = match game.can_undo() {
            true => undo,
            false => undo.bg(rgb(BUTTON_OFF)).opacity(0.5),
        };
        let redo = game.can_redo();
        let redo = redo.then(|| self.come("redo", self.small_button(Act::Redo, "Put it back")));
        let tv = self.small_button(Act::Tv, "TV");
        corner().children(redo).child(undo).child(tv)
    }

    fn render_turn(
        &mut self,
        turn: &Turn,
        editing: Option<Edit>,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let title = headline(turn.title.clone(), fit(&turn.title, 92., SIDE, window));
        let sub = fit(&turn.sub, 24., SIDE, window).max(17.);
        // The longest steps get a little less air, so all of it fits.
        let busy = !turn.marks.is_empty() && turn.must_show || turn.leeway.is_some();
        // What a choice brings comes in by itself. What was there all along, or
        // came with the step, doesn't.
        let place = format!("{} {}", turn.title, turn.sub);
        let new = self.motion.is_new("place", &place);
        let come = |name: &str, what: Div| {
            let name = format!("{place} {name}");
            let part = self.motion.enter_unless(new, "come", name, ARRIVE);
            arriving(what, part, [0., -10.])
        };
        let side = div()
            .flex_1()
            .pt(u(20.))
            .pl(u(20.))
            .pr(u(32.))
            .flex()
            .flex_col()
            .gap(u(if busy { 16. } else { 24. }))
            .child(div().flex_none().child(title).child(match &turn.role {
                Some(role) => {
                    let rule = self.targets.over(Act::Rule(role.clone()));
                    // Easier to hit than its text is tall.
                    let rule = div().absolute().inset(u(-12.)).child(rule);
                    div()
                        .flex()
                        .child(prose(turn.sub.clone(), sub, MUTED).relative().child(rule))
                }
                None => prose(turn.sub.clone(), sub, MUTED),
            }))
            .children(
                turn.warning
                    .clone()
                    .map(|w| come(&w, prose(w.clone(), 23., WARNING))),
            )
            .child(prose(
                turn.ask.clone(),
                if busy { 23. } else { 26. },
                BRIGHT,
            ));

        let marks = turn.marks.iter().map(|mark| {
            let button = match (&mark.on, mark.active) {
                (Some(_), true) => Some("Cancel"),
                (Some(_), false) => Some("Change"),
                (None, true) => None,
                (None, false) => Some("Choose"),
            };
            let on = match (&mark.on, mark.active) {
                (_, true) => mark.ask.clone(),
                (Some(name), _) => name.clone(),
                (None, _) => "Nobody yet".to_string(),
            };
            div()
                .flex()
                .items_end()
                .justify_between()
                .child(
                    div()
                        .child(label(
                            short(&mark.reminder),
                            18.,
                            theme::effect(&mark.reminder),
                        ))
                        .child(come(
                            &format!("{} {on}", mark.reminder),
                            line(on.clone(), 28., if mark.active { GOLD } else { WHITE }),
                        )),
                )
                .children(button.map(|text| {
                    self.button(Act::Mark(mark.reminder.clone()))
                        .h(u(52.))
                        .px(u(18.))
                        .child(label(text, 19., TEXT))
                }))
        });
        let marked = !turn.marks.is_empty();
        let marks = marked.then(|| div().flex().flex_col().gap(u(10.)).children(marks));

        // With the marks on show, who is on the card has been said.
        let chosen = turn.chosen.as_ref().filter(|_| !(marked && turn.must_show));
        let mut effect = turn.effect.clone();
        // It follows from the character as well, so it comes after that.
        let named = turn.naming.is_some().then(|| effect.take()).flatten();
        let chosen = chosen.map(|(heading, text)| {
            let size = fit(text, 32., SIDE, window).max(23.);
            div()
                .flex()
                .flex_col()
                .child(label(heading.clone(), 18., MUTED))
                .child(come(text, prose(text.clone(), size, WHITE)))
                .children(effect.map(|e| come(&e, prose(e.clone(), 21., TEXT).mt(u(4.)))))
        });
        let side = match turn.marks_last {
            true => side.children(chosen).children(marks),
            false => side.children(marks).children(chosen),
        };
        let side = side.children(turn.naming.as_ref().map(|naming| {
            let (name, color) = match (&naming.on, naming.needed) {
                (Some(name), _) => (name.clone(), WHITE),
                (None, true) => ("Not chosen yet".into(), GOLD),
                (None, false) => ("No one".into(), WHITE),
            };
            let does = match (editing, &naming.on) {
                (Some(Edit::Name), _) => "Close",
                (_, Some(_)) => "Change",
                (_, None) => "Choose",
            };
            let size = fit(&name, 32., 300., window).max(23.);
            let button = self.button(Act::Edit(Edit::Name)).h(u(60.)).px(u(20.));
            div()
                .flex()
                .flex_col()
                .child(
                    div()
                        .flex()
                        .items_end()
                        .justify_between()
                        .child(
                            div()
                                .child(label(naming.label, 18., MUTED))
                                .child(come(&name, prose(name.clone(), size, color))),
                        )
                        .child(button.child(label(does, 19., TEXT))),
                )
                .children(named.map(|e| prose(e, 21., TEXT).mt(u(4.))))
        }));

        let chosen = turn.chosen.as_ref().map(|(_, text)| text);
        let fate = |(name, dies): &(String, bool), alone: bool| {
            let options = [(true, "Dies"), (false, "Survives")].map(|(value, text)| {
                let on = *dies == value;
                self.option(Act::Dies(name.clone(), value), on)
                    .h(u(if alone { 64. } else { 56. }))
                    .map(|b| if alone { b.flex_1() } else { b.w(u(112.)) })
                    .child(line(text, 21., if on { GOLD } else { TEXT }))
            });
            let size = fit(name, 28., 150., window);
            div()
                .flex()
                .items_center()
                .gap(u(10.))
                // The name is just above when it is who they chose.
                .children((!alone).then(|| line(name.clone(), size, WHITE).flex_1()))
                .children(options)
        };
        let other = turn.instead.as_ref().and_then(|i| i.on.as_ref());
        let (others, victims): (Vec<_>, Vec<_>) =
            (turn.victims.iter()).partition(|(name, _)| Some(name) == other);
        let alone = matches!(victims.as_slice(), [(only, _)] if Some(only) == chosen);
        let victims = victims.into_iter().map(|victim| fate(victim, alone));
        let side = side.children((!turn.victims.is_empty()).then(|| {
            come(
                "victims",
                div().flex().flex_col().gap(u(10.)).children(victims),
            )
        }));
        let side = side.children(turn.instead.as_ref().map(|instead| {
            let (text, color) = match &instead.on {
                Some(name) => (name.clone(), WHITE),
                None => ("Tap a player in the circle".into(), GOLD),
            };
            let size = fit(&text, 32., SIDE, window).max(23.);
            let others = others.into_iter().map(|other| fate(other, true).mt(u(10.)));
            let instead_of = div()
                .flex()
                .flex_col()
                .child(label("Dies instead", 18., MUTED))
                .child(come(&text, prose(text.clone(), size, color)))
                .children(
                    instead
                        .effect
                        .clone()
                        .map(|e| prose(e, 21., TEXT).mt(u(4.))),
                )
                .children(others);
            come("instead", instead_of)
        }));
        let side = side.children((!turn.heirs.is_empty()).then(|| {
            let heirs = turn.heirs.iter().map(|name| {
                let on = turn.heir.as_ref() == Some(name);
                let width = (SIDE - 10. * 2.) / turn.heirs.len() as f32 - 16.;
                let size = fit(name, 21., width, window);
                self.option(Act::Heir(name.clone()), on)
                    .flex_1()
                    .min_w_0()
                    .h(u(64.))
                    .child(line(name.clone(), size, if on { GOLD } else { TEXT }))
            });
            let heirs = div()
                .flex()
                .flex_col()
                .gap(u(10.))
                .child(label("Who becomes the Imp?", 20., TEXT))
                .child(div().flex().gap(u(10.)).children(heirs));
            come("heirs", heirs)
        }));

        let small = |text: &String, color| {
            let size = fit(text, 20., SIDE, window);
            prose(text.clone(), if size >= 17. { size } else { 18. }, color)
        };
        let facts = [
            turn.truth.as_ref().map(|t| small(t, BRIGHT)),
            turn.leeway.as_ref().map(|t| small(t, WARNING)),
            turn.before.as_ref().map(|t| small(t, MUTED)),
        ];
        let any = facts.iter().any(Option::is_some);
        let side = side.children(any.then(|| {
            let facts = facts.into_iter().flatten();
            come("facts", div().flex().flex_col().gap(u(3.)).children(facts))
        }));

        let side = side.children((!turn.choices.is_empty()).then(|| self.render_answers(turn)));

        if !turn.must_show {
            let offer = turn.faces.first().filter(|_| !turn.waiting);
            let told = turn.choices.iter().find(|c| c.on);
            return side.children(offer.and(told).map(|told| {
                self.button(Act::Show).h(u(68.)).child(line(
                    format!("Show “{}” on a card", told.text),
                    23.,
                    WHITE,
                ))
            }));
        }
        let edit = turn.edit.map(|edit| {
            self.button(Act::Edit(edit))
                .flex_1()
                .h(u(if turn.faces.is_empty() { 68. } else { 216. }))
                .child(label(
                    match (editing.is_some(), turn.faces.is_empty()) {
                        (true, _) => "Close",
                        (false, true) if edit == Edit::Bluffs => "Choose three bluffs",
                        (false, true) => "Choose the character",
                        _ => "Change",
                    },
                    19.,
                    TEXT,
                ))
        });
        let preview = turn.faces.iter().find(|f| {
            // The one the main button would show, or else the last.
            !self
                .game()
                .is_some_and(|g| g.drafts.values().any(|d| d.seen.contains(f)))
        });
        let preview = preview.or(turn.faces.last()).cloned().map(|face| {
            let small = self.render_face(&face, 288. / theme::WIDTH, window, cx);
            self.button(Act::Show)
                .w(u(300.))
                .h(u(216.))
                .child(small.bg(rgb(theme::GROUND)))
        });
        side.child(div().flex().gap(u(12.)).children(preview).children(edit))
    }

    fn render_answers(&self, turn: &Turn) -> Div {
        let count = turn.choices.len();
        let rows = turn.choices.chunks(match count {
            5 | 6 => 3,
            _ => count.min(4),
        });
        let tall = count <= 4;
        let notes = turn.choices.iter().any(|c| !c.note.is_empty());
        div()
            .flex()
            .flex_col()
            .gap(u(10.))
            .children(rows.map(|row| {
                div().flex().gap(u(12.)).children(row.iter().map(|choice| {
                    let color = if choice.on { GOLD } else { 0xc9aeab };
                    let size = if tall { 58. } else { 40. };
                    let height = (size * 1.2_f32).round();
                    let ring = format!("{} {} {}", turn.title, turn.sub, choice.text);
                    let ring = self.ring(&ring, choice.on);
                    self.button(Act::Answer(choice.answer.clone()))
                        .flex_1()
                        .flex_col()
                        .h(u(if tall { 128. } else { 92. }))
                        .child(
                            line(choice.text.clone(), size, color)
                                .relative()
                                .line_height(u(height))
                                .children(ring.map(|ring| {
                                    ring.left(u(-26.))
                                        .right(u(-26.))
                                        .top(u(-5.))
                                        .h(u(height + 14.))
                                })),
                        )
                        .children(notes.then(|| {
                            label(choice.note, 18., color).mt(u(if tall { 14. } else { 4. }))
                        }))
                }))
            }))
    }

    fn render_buttons(
        &mut self,
        game: &GameStateBase,
        turn: &Turn,
        draft: &turn::Draft,
        window: &Window,
        cx: &Context<Self>,
    ) -> Div {
        let play = self.game().expect("it is being shown");
        let steps = play.row_steps(game);
        let here = steps
            .iter()
            .position(|s| s.step.name == game.current_night_step);
        let first = play.place == Place::Step && here.is_none_or(|at| at == 0);
        let dawn = turn.title == "Dawn" && turn.wake.is_empty();
        let next = here.and_then(|at| steps.get(at + 1)).map(|step| {
            let name = turn::label(step, &play.draft(step));
            match step.wake.as_slice() {
                [_] if name != step.step.name => {
                    format!("Next: {name}, {}", polish(&step.step.name))
                }
                _ => format!("Next: {name}"),
            }
        });
        let step = &game.current_night_step;
        let tells = if draft.done || play.place != Place::Step {
            play.tells(step)
        } else {
            &turn.tells
        };
        let told = match (draft.done, &play.place) {
            (false, Place::Step) => Some(0),
            _ => play.next_tell(step),
        };
        let told = told.and_then(|at| tells.get(at));
        let next = told.map(|tell| format!("Next: {}", tell.who)).or(next);
        let show = turn.next_face(draft).is_some();
        let (text, note) = if dawn {
            (format!("Begin day {}", game.day_number + 1), None)
        } else if show && !turn.waiting {
            (
                "Show the card".into(),
                Some(format!("To {}", turn::list(&turn.wake))),
            )
        } else if first {
            ("Start the night".into(), None)
        } else if turn.waiting {
            ("Skip for now".into(), next)
        } else {
            let text = match turn.wake.as_slice() {
                [] => "Done".into(),
                [only] => format!("Put {only} to sleep"),
                _ if turn.title == "Minions" => "Put the Minions to sleep".into(),
                _ => "Put them to sleep".into(),
            };
            (text, next)
        };
        let ready = !turn.waiting && !(dawn && turn.warning.is_some());
        let play = self.game().expect("it is being shown");
        let seats = first && play.can_unbegin(game);
        let back = (!first || seats).then(|| {
            self.button(Act::Back)
                .w(u(112.))
                .h(u(92.))
                .mx(u(20.))
                .child(line(if seats { "Seats" } else { "Back" }, 21., TEXT))
        });
        let width = if back.is_none() { 416. } else { 276. };
        let size = fit(&text, 30., width, window);
        let note = note.unwrap_or_default();
        self.mean(
            format!("{text} {} {}", turn.title, game.current_night_step),
            cx,
        );
        div()
            .h(u(124.))
            .flex()
            .children(back)
            .child(if turn.is_stuck() {
                self.idle_button("Choose who dies").flex_1()
            } else {
                self.main_button(Act::Main, text, note, ready, size)
            })
    }

    /// Characters to put on the card or in the bluffs, in place of the circle.
    fn render_choices(
        &mut self,
        game: &GameStateBase,
        edit: Edit,
        turn: &Turn,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let (name, about) = match edit {
            Edit::Bluffs => (
                "Three bluffs",
                "Tap a character to add it or take it out.".into(),
            ),
            Edit::Character => ("What the card says", turn.truth.clone().unwrap_or_default()),
            Edit::Name => (
                turn.naming.as_ref().map_or("", |naming| naming.label),
                format!("Tap the character {} points at.", list(&turn.wake)),
            ),
        };
        let bluffs = game.demon_bluffs.iter().map(|b| b.name.clone());
        let on: Vec<String> = match edit {
            Edit::Bluffs => bluffs.collect(),
            Edit::Character => turn.character.clone().into_iter().collect(),
            Edit::Name => {
                let naming = turn.naming.iter();
                naming.filter_map(|naming| naming.on.clone()).collect()
            }
        };
        const CELL: Cell = Cell {
            width: 140.,
            height: 104.,
            icon: 60.,
            text: 17.,
        };
        let choices = turn::characters(game, edit);
        let good_only = edit == Edit::Name && turn.naming.as_ref().is_some_and(|n| n.good_only);
        let fits = |c: &&CharacterOut| {
            turn.kind.is_none_or(|kind| c.category == kind)
                && !(good_only && turn::is_evil_character(c))
        };
        let choices: Vec<Div> = choices
            .iter()
            .filter(fits)
            .map(|character| {
                let on = on.contains(&character.name);
                let act = Act::Pick(character.name.clone());
                self.character_cell(character, act, on, CELL, window, cx)
            })
            .collect();
        let choices = div()
            .pt(u(14.))
            .pl(u(26.))
            .pr(u(24.))
            .child(title(name, 60.))
            .child(prose(about, 22., MUTED).mt(u(6.)))
            .child(
                div()
                    .mt(u(26.))
                    .ml(u(-14.))
                    .flex()
                    .flex_col()
                    .gap(u(14.))
                    .children(in_rows(6, choices)),
            );
        self.come(name, choices)
    }

    /// Along the bottom of a sheet, which has no row at the top: that the last
    /// change didn't work, or that the server can't be reached.
    pub(super) fn render_trouble(&self, window: &Window) -> Option<Div> {
        const ROOM: f32 = 620.;
        let failed = self.game()?.failed.as_ref();
        let Some(failed) = failed else {
            return self.render_lost().map(|lost| div().child(lost));
        };
        let what = format!("{} did not work", failed.what);
        let size = fit(&what, 21., 350., window);
        let why = fit_label(&failed.why, 17., 350., window);
        let up = self.motion.enter("trouble", "", ARRIVE);
        let bar = div()
            .absolute()
            .left_0()
            .bottom(u(-84. * (1. - up)))
            .w(u(ROOM))
            .h(u(84.))
            .px(u(26.))
            .flex()
            .items_center()
            .gap(u(10.))
            .bg(rgb(0x1c0607))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(line(what, size, WARNING))
                    .child(label(failed.why.clone(), why, TEXT)),
            );
        let bar = bar.child(self.small_button(Act::TryAgain, "Try again"));
        Some(bar.child(self.small_button(Act::CloseError, "Close")))
    }

    /// Along the bottom while the server can't be reached.
    pub(super) fn render_lost(&self) -> Option<impl IntoElement + use<>> {
        let reason = self.game()?.lost.clone()?;
        let up = self.motion.enter("lost", "", ARRIVE);
        Some(
            div()
                .absolute()
                .left_0()
                .bottom(u(-54. * (1. - up)))
                .w(u(theme::STAGE))
                .h(u(54.))
                .pl(u(26.))
                .flex()
                .items_center()
                .gap(u(16.))
                .bg(rgb(0x1c0607))
                .child(line("No connection", 24., WARNING))
                .child(label(
                    format!("{}. Trying again.", polish(&reason)),
                    18.,
                    BRIGHT,
                )),
        )
    }
}

fn corner() -> Div {
    let corner = div().flex_none().ml(u(24.)).flex();
    corner.items_center().gap(u(10.))
}

pub(super) fn sets_up(reminder: &str) -> bool {
    let of = ["Washerwoman's ", "Librarian's ", "Investigator's "];
    of.iter().any(|of| reminder.starts_with(of))
}

/// How a dead player died, as far as the storyteller cares.
fn died(game: &GameStateBase, player: &PlayerOut) -> Option<&'static str> {
    let tonight = game.deaths_to_announce.contains(&player.name);
    (!player.is_alive).then_some(match (player.secretly_alive, tonight) {
        (true, _) => "Secretly alive",
        (_, true) => "Died tonight",
        _ => "Dead",
    })
}

/// The reminders to show under a name, those that change their answers first
/// and those that only set up a card last.
fn effects(player: &PlayerOut) -> Vec<String> {
    // Who really is the Drunk is said by their character.
    let said = ["Is the Drunk", "Is the Lunatic", "Dead"];
    let names = player.reminders.iter().map(|r| r.name.clone());
    let mut names: Vec<String> = names.filter(|n| !said.contains(&n.as_str())).collect();
    names.sort_by_key(|name| match name.as_str() {
        "Poisoned" => 0,
        name if name.starts_with("Drunk") => 0,
        name if sets_up(name) => 2,
        _ => 1,
    });
    names.dedup();
    names
}
