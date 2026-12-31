//! Step 1: which script, and about how many players.

use deaths_door::game_state::Phase;
use deaths_door::routes::game::GameStateResponse;
use deaths_door::script_name::ScriptName;
use gpui::{Context, Div, Window, div, prelude::*};

use super::super::plan::{FEWEST, MOST, split, type_name};
use super::super::theme::{EVIL, GOLD, MUTED, RED, TEXT, WHITE, label, line, title, u};
use super::super::{Act, App, marks};
use super::Do;

fn about(script: ScriptName) -> &'static str {
    match script {
        ScriptName::TroubleBrewing => "Best for a first game",
        ScriptName::SectsAndViolets => "Twisted information, and madness",
        ScriptName::BadMoonRising => "Many deaths, and ways round them",
    }
}

impl App {
    pub(super) fn render_script(
        &mut self,
        state: &GameStateResponse,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let game = &state.base;
        let (chosen, players, seats) = {
            let plan = &self.setup().plan;
            (plan.script, plan.players(), plan.table.seats)
        };
        let scripts = ScriptName::ALL.map(|script| {
            let on = script == chosen;
            let act = Act::Setup(Do::Script(script));
            let color = if on || self.pressed(&act) { GOLD } else { TEXT };
            let name = line(script.display().replace("and", "&"), 32., color).relative();
            let name = name.children(self.ring(script.display(), on).map(|ring| {
                let ring = ring.left(u(-34.)).right(u(-34.));
                ring.top(u(-10.)).h(u(62.))
            }));
            self.button(act)
                .w(u(420.))
                .h(u(118.))
                .pl(u(48.))
                .flex_col()
                .items_start()
                .child(name)
                .child(label(about(script), 18., MUTED).mt(u(12.)))
        });

        // Not the game this one was just dealt as.
        let dealt = self.setup().plan.still_dealt(Some(game.game_id));
        let playing = !game.players.is_empty() && game.winner.is_none() && !dealt;
        let resume = playing.then(|| {
            let when = match game.phase {
                Phase::Day => format!("day {}", game.day_number),
                _ => format!("night {}", game.day_number + 1),
            };
            let players = game.players.len();
            div()
                .child(label(
                    format!("Your last game is on {when}, with {players} players."),
                    20.,
                    MUTED,
                ))
                .child(
                    self.button(Act::Setup(Do::Resume))
                        .mt(u(14.))
                        .w(u(420.))
                        .h(u(76.))
                        .child(line("Resume last game", 23., WHITE)),
                )
        });
        let left = div()
            .w(u(500.))
            .h_full()
            .pt(u(20.))
            .pb(u(32.))
            .pl(u(26.))
            .flex()
            .flex_col()
            .child(title("New game", 88.))
            .child(line("Choose a script", 22., MUTED).mt(u(30.)).mb(u(14.)))
            .child(div().flex().flex_col().gap(u(12.)).children(scripts))
            .child(div().flex_1())
            .children(resume);

        let step = |by: isize, can: bool| {
            let sign = marks::sign(by > 0).w(u(36.)).h(u(36.));
            self.button(Act::Setup(Do::Expect(by)))
                .size(u(92.))
                .child(sign)
                .when(!can, |button| button.opacity(0.35))
        };
        let count = div()
            .w(u(380.))
            .h(u(164.))
            .flex()
            .items_end()
            .justify_center()
            .gap(u(16.))
            .child(self.motion.count(
                "expected",
                seats as f32,
                line(seats.to_string(), 158., WHITE).line_height(u(164.)),
            ))
            .child(
                div()
                    .mb(u(24.))
                    .child(line("players", 28., TEXT).line_height(u(34.)))
                    .child(line("expected", 28., TEXT).line_height(u(34.))),
            );
        let rows = split(seats).into_iter().enumerate().map(|(kind, count)| {
            let evil = kind > 1;
            let (color, ink) = if evil { (EVIL, RED) } else { (TEXT, TEXT) };
            let scratched = self.motion.draw("tally", kind.to_string(), count as f32);
            div()
                .h(u(100.))
                .flex()
                .items_center()
                .child(div().w(u(92.)).flex().justify_center().child(line(
                    count.to_string(),
                    76.,
                    WHITE,
                )))
                .child(
                    div()
                        .w(u(210.))
                        .pl(u(28.))
                        .flex()
                        .items_center()
                        .gap(u(10.))
                        .children(evil.then(|| marks::horns(EVIL).w(u(25.)).h(u(18.)).flex_none()))
                        .child(
                            line(type_name(kind, count), 32., color)
                                .when(evil, |name| name.italic()),
                        ),
                )
                .child(
                    marks::tally(scratched, ink)
                        .w(u(330.))
                        .h(u(76.))
                        .flex_none(),
                )
        });
        let right = div()
            .flex_1()
            .pt(u(20.))
            .pl(u(80.))
            .pr(u(32.))
            .child(
                div()
                    .h(u(164.))
                    .flex()
                    .items_center()
                    .child(step(-1, seats > players.max(FEWEST)))
                    .child(count)
                    .child(step(1, seats < MOST)),
            )
            .child(
                div()
                    .mt(u(48.))
                    .flex()
                    .flex_col()
                    .gap(u(12.))
                    .children(rows),
            );

        self.mean("setup script".into(), cx);
        let note = format!("{}, {seats} expected", chosen.display());
        let text = if players == 0 {
            "Add players"
        } else {
            "Players"
        };
        let note = if players == 0 {
            note
        } else {
            format!("{players} so far")
        };
        let size = super::super::theme::fit(text, 30., 400., window);
        let main = self.main_button(Act::Main, text, note, true, size);
        div()
            .size_full()
            .relative()
            .flex()
            .flex_col()
            .child(self.setup_top(state, None))
            .child(div().flex_1().min_h_0().flex().child(left).child(right))
            .child(
                div()
                    .absolute()
                    .right_0()
                    .bottom_0()
                    .w(u(456.))
                    .flex()
                    .child(main),
            )
            .children(self.render_lost())
    }
}
