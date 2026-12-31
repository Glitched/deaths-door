//! The day: the morning's news, the town with its timer, and how the day ended.
//! The tablet lies on the table, so nothing secret shows until asked for.

use std::f32::consts::{PI, TAU};

use deaths_door::game_state::ExecutionResult;
use deaths_door::player::PlayerOut;
use deaths_door::routes::game::{GameStateBase, GameStateResponse};
use gpui::{Context, Div, FontWeight, Window, div, img, prelude::*};

use super::circle::{Layout, Seat};
use super::icons::{Scale, Tone};
use super::motion::{COUNT, Drawn, LIGHT, SLASH};
use super::theme::{
    BRIGHT, DEAD, GOLD, MUTED, TEXT, WARNING, WHITE, blood, fit, label, line, prose, title, u,
};
use super::today::{self, Page, View};
use super::{Act, App, marks, turn};

impl App {
    pub(super) fn render_day(
        &mut self,
        state: &GameStateResponse,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let game = self.game().expect("it is being shown");
        match game.today.page(state) {
            Page::Dawn => self.render_dawn(&state.base, window, cx),
            Page::Town => self.render_town(state, window, cx),
            Page::Nominate => self.render_nominate(&state.base, window, cx),
            Page::Count => self.render_count(&state.base, window, cx),
            Page::Counted => self.render_counted(&state.base, window, cx),
            Page::Sundown => self.render_sundown(&state.base, window, cx),
            Page::Someone => self.render_someone(&state.base, window, cx),
            Page::Ending => self.render_winner(&state.base, window, cx),
            Page::Recount => self.render_recount(&state.base, window, cx),
            Page::Result => self.render_result(&state.base, window, cx),
        }
    }

    /// The row at the top: which day, a line about it, and buttons.
    pub(super) fn day_top(&self, name: String, note: String, buttons: Vec<Div>) -> Div {
        let game = self.game().expect("it is being shown");
        // What went wrong needs their room.
        let buttons = buttons.into_iter().filter(|_| game.failed.is_none());
        div()
            .h(u(72.))
            .pl(u(26.))
            .pr(u(32.))
            .flex()
            .items_center()
            .child(title(name, 52.))
            .child(
                div()
                    .ml(u(18.))
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .child(label(note, 20., MUTED)),
            )
            .children(buttons.map(|button| button.ml(u(10.))))
            .child(self.render_corner().ml(u(10.)))
    }

    /// The main button's row, with room for a smaller one beside it.
    pub(super) fn day_buttons(
        &mut self,
        side: Option<(Act, &'static str)>,
        text: String,
        ready: bool,
        window: &Window,
        cx: &Context<Self>,
    ) -> Div {
        self.mean(text.clone(), cx);
        let room = if side.is_some() { 256. } else { 424. };
        let size = fit(&text, 30., room, window);
        let side = side.map(|(act, text)| self.side_button(act, text));
        div().flex().children(side).child(self.main_button(
            Act::Main,
            text,
            String::new(),
            ready,
            size,
        ))
    }

    pub(super) fn fix_button(&self) -> Div {
        self.small_button(Act::FixMistake, "Fix a mistake")
    }

    /// The smaller button beside the main one.
    pub(super) fn side_button(&self, act: Act, text: &'static str) -> Div {
        self.button(act)
            .w(u(132.))
            .h(u(92.))
            .mx(u(20.))
            .px(u(8.))
            .child(
                prose(text, 21., TEXT)
                    .w_full()
                    .text_center()
                    .line_height(u(27.)),
            )
    }

    /// The main button's row when the game looks to be over, with why.
    pub(super) fn ending_buttons(
        &mut self,
        game: &GameStateBase,
        page: Page,
        window: &Window,
        cx: &Context<Self>,
    ) -> Option<Div> {
        let today = &self.game()?.today;
        let (why, wins) = today.ending(game).filter(|_| page.settles())?;
        let (why, wins) = (why.to_string(), wins.to_string());
        let side = Some((Act::KeepPlaying, "Keep playing"));
        let buttons = self.day_buttons(side, wins, true, window, cx);
        let why = prose(why, 26., WHITE).pl(u(20.)).pr(u(32.)).pb(u(20.));
        Some(div().flex().flex_col().child(why).child(buttons))
    }

    /// Everyone as the town sees them.
    pub(super) fn town(&self, game: &GameStateBase) -> Vec<Seat> {
        let seat = |player: &PlayerOut| {
            let act = Act::Seat(player.id);
            let dead = !today::known_alive(game, player);
            let note = match (dead, player.has_used_dead_vote) {
                (false, _) => "",
                (true, false) => "Dead, 1 vote",
                (true, true) => "Dead, no vote",
            };
            Seat {
                name: player.name.clone(),
                note: note.into(),
                quiet_note: true,
                dead,
                pressed: self.pressed(&act),
                act: Some(act),
                ..Seat::default()
            }
        };
        game.players.iter().map(seat).collect()
    }

    fn render_dawn(
        &mut self,
        game: &GameStateBase,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let today = self.game().expect("it is being shown").today.clone();
        let left = game.deaths_to_announce.len();
        let total = today.told.len() + left;
        let next = game.deaths_to_announce.first();
        let status = match (next, today.told.last()) {
            (Some(_), None) if left == 1 => "One death to announce".into(),
            (Some(_), None) => format!("Death 1 of {left} to announce"),
            (Some(_), Some(last)) => {
                format!(
                    "Death {} of {total}. {last} is announced.",
                    today.told.len() + 1
                )
            }
            (None, Some(_)) => "Announced to the town".into(),
            (None, None) => "A quiet night".into(),
        };
        let name = match (next, today.told.as_slice()) {
            (Some(name), _) => name.clone(),
            (None, []) => "Nobody died".into(),
            (None, told) => turn::list(told),
        };
        let size = fit(&name, 124., 800., window).max(40.);
        let told = next.is_none() && !today.told.is_empty();
        let strike = told.then(|| self.motion.enter("struck", &name, SLASH.lasting(0.24)));
        let headline = if next.is_some() {
            blood(name.clone(), size)
        } else {
            struck(&name, size, if told { DEAD } else { BRIGHT }, strike)
        };
        let light = self.motion.enter("headline", &name, LIGHT.lasting(0.4));
        let headline = headline.opacity(light);
        let ways = next.map(|name| {
            let ways = today.ways(name).into_iter().enumerate();
            let ways = ways.map(|(i, (text, _))| {
                let on = i == today.way;
                self.option(Act::Found(i), on)
                    .h(u(64.))
                    .px(u(20.))
                    .child(line(text, 22., if on { GOLD } else { TEXT }))
            });
            let more = self.button(Act::MoreWays).h(u(64.)).px(u(20.)).child(line(
                "Three more",
                22.,
                TEXT,
            ));
            div()
                .mt(u(34.))
                .child(label("How they were found", 20., MUTED))
                .child(
                    div()
                        .mt(u(10.))
                        .flex()
                        .gap(u(10.))
                        .children(ways)
                        .child(div().flex_1())
                        .child(more),
                )
        });
        let read = format!("“{}”", today::read_aloud(game, &today));
        let alive = game
            .players
            .iter()
            .filter(|p| today::known_alive(game, p))
            .count();
        // Before every death is known the server's number would give one away.
        let needed = if next.is_some() {
            alive.div_ceil(2)
        } else {
            game.execution_threshold
        };
        let count = |number: usize, label: &'static str| {
            div()
                .flex()
                .items_baseline()
                .gap(u(18.))
                .child(line(number.to_string(), 104., WHITE).line_height(u(108.)))
                .child(line(label, 26., TEXT))
        };
        let votes = if needed == 1 {
            "vote to execute"
        } else {
            "votes to execute"
        };
        let left = div()
            .pt(u(44.))
            .pl(u(26.))
            .pr(u(44.))
            .pb(u(26.))
            .flex()
            .flex_col()
            .child(line(status, 26., MUTED))
            .child(
                div()
                    .h(u(136.))
                    .flex_none()
                    .flex()
                    .items_center()
                    .child(headline),
            )
            .children(ways)
            .child(label("Read aloud", 20., MUTED).mt(u(34.)))
            .child(prose(read, 38., WHITE).mt(u(6.)).line_height(u(50.)))
            .child(div().flex_1())
            .child(
                div()
                    .flex()
                    .gap(u(72.))
                    .child(count(alive, "alive"))
                    .child(count(needed, votes)),
            );

        let shown = self.peeking();
        let toggle = if shown { "Hide" } else { "Show" };
        let mut right = div()
            .flex_1()
            .pt(u(38.))
            .pl(u(20.))
            .pr(u(32.))
            .flex()
            .flex_col()
            .gap(u(22.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(line("Only for you, today", 26., WHITE))
                    .child(self.small_button(Act::Peek, toggle)),
            );
        if shown {
            let notes = div().flex().flex_col().gap(u(22.));
            let notes = notes.children(self.render_notes(game, cx));
            right = right.child(self.come("notes", notes));
        }
        let buttons = match self.ending_buttons(game, Page::Dawn, window, cx) {
            Some(buttons) => buttons,
            None => {
                let text = match next {
                    Some(name) => format!("Announce {name}"),
                    None => "Start discussion".into(),
                };
                self.day_buttons(None, text, true, window, cx)
            }
        };
        let day = format!("Day {}", game.day_number);
        self.frame(
            self.day_top(day, "Dawn".into(), vec![self.fix_button()]),
            left,
            right,
            buttons,
        )
    }

    /// What only the storyteller may see, player by player.
    fn render_notes(&mut self, game: &GameStateBase, cx: &mut Context<Self>) -> Vec<Div> {
        let notes = today::notes(game);
        if notes.is_empty() {
            return vec![prose("Nothing to remember today.", 21., TEXT)];
        }
        let rows = notes.into_iter().map(|(player, text)| {
            let evil = turn::is_evil(player);
            let truth = turn::character(game, &player.true_character);
            let icon = truth.map_or(player.character.icon_path.clone(), |c| c.icon_path);
            let tone = if evil { Tone::Evil } else { Tone::Bone };
            let icon = self.icon(&icon, tone, Scale::Seat, cx);
            let picture = icon.map(|image| {
                let picture = img(image).absolute().left(u(-15.)).top(u(-15.));
                picture.size(u(90.))
            });
            div()
                .flex()
                .gap(u(18.))
                .child(div().relative().flex_none().size(u(60.)).children(picture))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(line(player.name.clone(), 32., WHITE))
                        .child(prose(text, 21., TEXT)),
                )
        });
        rows.collect()
    }

    fn render_town(
        &mut self,
        state: &GameStateResponse,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let game = &state.base;
        let shown = self.peeking();
        let mut seats = self.town(game);
        if shown {
            let secret = self.seats(game, cx);
            for (seat, secret) in seats.iter_mut().zip(secret) {
                let dead = seat.dead;
                let note = std::mem::take(&mut seat.note);
                *seat = secret;
                if dead {
                    seat.note = note;
                    seat.quiet_note = true;
                }
            }
        }
        let layout = self.stage(seats.len());
        let timer = &state.timer;
        let full = self.game().expect("it is being shown").today.timer.max(1);
        let part = timer.seconds as f32 / full as f32;
        let part = self.motion.follow("clock", "", part, COUNT);
        let arc = layout.clock().draw(-PI / 2., TAU * part);
        let left = div()
            .child(arc.absolute().inset_0())
            .child(self.circle(layout, seats, window))
            .child(self.render_clock(state, layout));

        let alive = game.living_player_count;
        let needed = game.votes_to_take_block;
        let motion = self.motion.clone();
        let count = |number: usize, about: &'static str| {
            let shown = line(number.to_string(), 104., WHITE).line_height(u(108.));
            div()
                .child(motion.count(about, number as f32, shown))
                .child(line(about, 24., TEXT))
        };
        let open = !game.nominations_closed;
        let votes = if needed == 1 {
            "vote needed now"
        } else {
            "votes needed now"
        };
        let (block, color) = match (&game.chopping_block, game.tied_votes) {
            (Some(block), _) => {
                let with = block.votes.map(|v| format!(" with {v}"));
                let with = with.unwrap_or_default();
                (
                    format!("{} is on the block{with}.", block.player_name),
                    WHITE,
                )
            }
            (None, Some(tied)) => (format!("Tied on {tied}. Nobody is on the block."), MUTED),
            _ => ("Nobody is on the block.".into(), MUTED),
        };
        let presets = [3, 5, 8].map(|minutes| {
            let on = full == minutes * 60;
            let text = label(format!("{minutes} min"), 20., if on { GOLD } else { TEXT });
            let ring = self.ring(&format!("timer {minutes}"), on).map(|ring| {
                let ring = ring.left(u(-13.)).right(u(-13.));
                ring.top(u(-6.)).h(u(38.))
            });
            self.button(Act::TimerSet(minutes * 60))
                .w(u(100.))
                .h(u(54.))
                .child(text.relative().children(ring))
        });
        let (peek, note) = if shown {
            ("Hide roles now", "Hides by itself in a few seconds")
        } else {
            ("Show roles", "Shows for 10 seconds")
        };
        let note_color = if shown { GOLD } else { 0xc9aeab };
        let ending = self.ending_buttons(game, Page::Town, window, cx);
        let toggle = self
            .option(Act::Peek, shown)
            .flex_col()
            .h(u(92.))
            .child(line(peek, 26., if shown { GOLD } else { WHITE }))
            .child(label(note, 18., note_color));
        let right = div()
            .flex_1()
            .pt(u(20.))
            .pl(u(20.))
            .pr(u(32.))
            .flex()
            .flex_col()
            .gap(u(24.));
        let public = |right: Div| {
            right
                .child(
                    div()
                        .flex()
                        .gap(u(48.))
                        .child(count(alive, "alive"))
                        .when(open, |counts| counts.child(count(needed as usize, votes))),
                )
                .child(prose(block, 24., color))
                .children(
                    game.storyteller_note
                        .as_ref()
                        .map(|note| prose(turn::polish(note), 23., WARNING)),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(u(10.))
                        .child(line("Timer", 22., TEXT).mr(u(12.)))
                        .children(presets),
                )
        };
        // What to remember takes the place of what the town knows anyway.
        let right = match shown {
            true => {
                let notes = div().flex().flex_col().gap(u(24.));
                let notes = notes.children(self.render_notes(game, cx));
                right.child(toggle).child(self.come("notes", notes))
            }
            false => public(right).child(toggle),
        };
        let buttons = match ending {
            Some(buttons) => buttons,
            None if today::can_nominate(game) => self.day_buttons(
                Some((Act::View(View::Sundown), "End the day")),
                "New nomination".into(),
                true,
                window,
                cx,
            ),
            None => self.day_buttons(None, "End the day".into(), true, window, cx),
        };
        let day = format!("Day {}", game.day_number);
        let others = vec![
            self.small_button(Act::Characters, "Characters"),
            self.fix_button(),
            self.small_button(Act::View(View::Ending), "End the game"),
        ];
        self.frame(
            self.day_top(day, String::new(), others),
            left,
            right,
            buttons,
        )
    }

    /// The clock inside the circle, and its buttons.
    fn render_clock(&self, state: &GameStateResponse, layout: Layout) -> Div {
        let timer = &state.timer;
        let left = timer.seconds;
        let full = self.game().expect("it is being shown").today.timer;
        let clock = format!("{}:{:02}", left / 60, left % 60);
        let (status, color) = match (timer.is_running, left) {
            (true, _) => ("Time left", WHITE),
            (_, 0) => ("Time is up", WARNING),
            (_, left) if left < full => ("Paused", MUTED),
            _ => ("Ready", MUTED),
        };
        let run = match (timer.is_running, left) {
            (true, _) => "Pause",
            (_, 0) => "Reset",
            _ => "Start",
        };
        let add = |minutes: i64, text: &'static str| {
            self.button(Act::TimerAdd(minutes * 60))
                .w(u(98.))
                .h(u(72.))
                .child(label(text, 20., TEXT))
        };
        let run = self
            .button(Act::TimerRun)
            .w(u(150.))
            .h(u(72.))
            .child(line(run, 30., WHITE).font_weight(FontWeight::MEDIUM));
        let [x, y] = layout.centre;
        div()
            .absolute()
            .left(u(x - 220.))
            .top(u(y - 166.))
            .w(u(440.))
            .flex()
            .flex_col()
            .items_center()
            .child(line(status, 22., color))
            .child(
                div()
                    .h(u(190.))
                    .flex()
                    .items_center()
                    .child(blood(clock, if left >= 600 { 176. } else { 220. })),
            )
            .child(
                div()
                    .mt(u(6.))
                    .flex()
                    .gap(u(10.))
                    .child(add(-1, "−1 min"))
                    .child(run)
                    .child(add(1, "+1 min")),
            )
    }

    /// How the day ended. Looks the same whoever it was.
    fn render_result(
        &mut self,
        game: &GameStateBase,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let was_dead = self.game().expect("it is being shown").today.was_dead;
        let (name, said) = match &game.executed_today {
            None => (
                "Nobody".to_string(),
                "Nobody was executed today.".to_string(),
            ),
            Some(name) => {
                let said = match game.execution_result {
                    Some(ExecutionResult::Survived) => {
                        format!("{name} was executed, but did not die.")
                    }
                    _ if was_dead => format!("{name} was executed. They were already dead."),
                    _ => format!("{name} was executed and died."),
                };
                (name.clone(), said)
            }
        };
        let size = fit(&name, 124., 780., window);
        let survived = game.execution_result == Some(ExecutionResult::Survived);
        let died = game.executed_today.is_some() && !survived;
        // The town sees the name first, and then what became of them.
        let light = self.motion.enter("headline", &name, LIGHT.lasting(0.4));
        let blade = SLASH.lasting(0.24);
        let strike = died.then(|| self.motion.enter_after(0.45, "struck", &name, blade));
        let after = self
            .motion
            .enter_after(0.6, "after", &name, LIGHT.lasting(0.3));
        let left = div()
            .pb(u(80.))
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .child(struck(&name, size, if died { DEAD } else { TEXT }, strike).opacity(light))
            .child(
                prose(said, 32., BRIGHT)
                    .mt(u(18.))
                    .text_center()
                    .opacity(after),
            );
        let buttons = match self.ending_buttons(game, Page::Result, window, cx) {
            Some(buttons) => buttons,
            None => {
                let again = (Act::View(View::Nominate), "New nomination");
                let again = today::can_nominate(game).then_some(again);
                let night = format!("Begin night {}", game.day_number + 1);
                self.day_buttons(again, night, true, window, cx)
            }
        };
        let end = self.small_button(Act::View(View::Ending), "End the game");
        let day = format!("Day {}, sundown", game.day_number);
        let alive = format!("{} alive", game.living_player_count);
        self.frame(
            self.day_top(day, alive, vec![end]),
            left,
            div().flex_1(),
            buttons,
        )
    }

    /// Whether secrets show for a moment.
    pub(super) fn peeking(&self) -> bool {
        self.game().is_some_and(|game| game.peek.is_some())
    }
}

/// A name in large, with so much of the strike through it.
fn struck(name: &str, size: f32, color: u32, strike: Option<f32>) -> Div {
    line(name.to_string(), size, color)
        .relative()
        .line_height(u((size * 1.18).round()))
        .children(strike.map(|part| {
            let strike = marks::strike(Drawn::part(part))
                .absolute()
                .left(u(-12.))
                .right(u(-12.));
            strike.top(u(size * 0.56)).h(u(size * 0.24))
        }))
}
