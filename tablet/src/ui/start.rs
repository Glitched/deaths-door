//! Where the game runs: on this tablet or on another computer.

use deaths_door::game_state::Phase;
use gpui::{Div, IntoElement, StatefulInteractiveElement, Window, div, prelude::*, px, rgb};

use super::motion::ARRIVE;
use super::theme::{
    self, BRIGHT, GOLD, MUTED, OUTLINE, STAGE, TEXT, WARNING, WHITE, label, line, prose, title, u,
};
use super::{Act, App};

const KEYS: [[&str; 6]; 2] = [
    ["1", "2", "3", "4", "5", "."],
    ["6", "7", "8", "9", "0", ":"],
];

impl App {
    pub(super) fn render_start(&self, window: &Window) -> impl IntoElement + use<> {
        let here = !self.elsewhere;
        let (head, say, main) = if here {
            (
                "Use this tablet",
                "The TV opens a page from the tablet. Keep the tablet awake while you play.",
                if self.stays() {
                    "Back to the game"
                } else {
                    "Start on this tablet"
                },
            )
        } else {
            (
                "Connect to a server",
                "Type the address it shows. Both need to be on the same Wi-Fi.",
                "Connect",
            )
        };
        let ready = here || !self.address.trim().is_empty();
        let error = self.error.clone().map(|e| prose(e + ".", 26., WARNING));
        self.with_title(
            div()
                .pt(u(20.))
                .pl(u(26.))
                .pr(u(20.))
                .flex()
                .flex_col()
                .child(line("Where does the game run?", 26., WHITE).mb(u(16.)))
                .child(self.place(
                    Act::Here,
                    here,
                    "On this tablet",
                    "Nothing else needed. Works without the internet.",
                ))
                .child(
                    self.place(
                        Act::Elsewhere,
                        !here,
                        "On another computer",
                        "The tablet connects to a server that is already running.",
                    )
                    .mt(u(12.)),
                )
                .children((!here).then(|| self.render_address(window))),
            div()
                .pt(u(20.))
                .pl(u(20.))
                .pr(u(32.))
                .flex()
                .flex_col()
                .gap(u(20.))
                .child(prose(head, 48., WHITE).line_height(u(54.)))
                .child(prose(say, 26., BRIGHT))
                .children(error)
                .children((self.leaving && !self.stays()).then(|| {
                    let back = self.button(Act::Stay).h(u(60.)).px(u(20.));
                    let back = back.child(line("Back to the game", 21., TEXT));
                    div().flex().child(back)
                })),
            div()
                .flex()
                .child(self.main_button(Act::Start, main, String::new(), ready, 30.)),
        )
    }

    fn place(&self, act: Act, on: bool, name: &'static str, note: &'static str) -> Div {
        let (color, muted) = if on { (GOLD, 0xe5c98a) } else { (WHITE, MUTED) };
        self.option(act, on)
            .h(u(132.))
            .px(u(28.))
            .flex_col()
            .items_start()
            .child(line(name, 34., color))
            .child(line(note, 21., muted))
    }

    fn render_address(&self, window: &Window) -> impl IntoElement + use<> {
        let typed = !self.address.is_empty();
        let shown = if typed {
            self.address.clone()
        } else {
            "192.168.1.20".into()
        };
        let size = theme::fit(&shown, 28., 500., window);
        let used = &self.settings.server;
        let used = (!used.is_empty() && *used != self.address).then(|| {
            self.button(Act::UseAddress(used.clone()))
                .h(u(72.))
                .px(u(20.))
                .child(line(used.clone(), 21., TEXT))
        });
        let field = div()
            .w(u(560.))
            .h(u(72.))
            .px(u(16.))
            .flex()
            .items_center()
            .rounded(u(theme::CORNER))
            .border(px(1.))
            .border_color(rgb(OUTLINE))
            .child(line(shown, size, if typed { WHITE } else { theme::SPENT }))
            // Always listening, so the caret always shows.
            .child(div().ml(u(3.)).w(u(2.)).h(u(34.)).bg(rgb(GOLD)));
        let keys = KEYS.map(|row| {
            div().flex().gap(u(10.)).children(row.map(|key| {
                let letter = key.chars().next().expect("every key has a letter");
                self.button(Act::Type(letter))
                    .w(u(76.))
                    .h(u(72.))
                    .child(line(key, 28., WHITE))
            }))
        });
        let [top, bottom] = keys;
        let erase = self
            .button(Act::Erase)
            .w(u(120.))
            .h(u(72.))
            .child(line("Delete", 21., TEXT));
        div()
            .mt(u(32.))
            .flex()
            .flex_col()
            .gap(u(10.))
            .child(label("Address of the other server", 20., MUTED))
            .child(div().flex().gap(u(10.)).child(field).children(used))
            .child(top.mt(u(14.)))
            .child(bottom.child(erase))
    }
}

impl App {
    /// The game's name across the top, over the two parts.
    pub(super) fn with_title(&self, left: Div, right: Div, buttons: Div) -> Div {
        let name = title("Death’s Door", 120.).line_height(u(140.));
        let top = div().h(u(248.)).pt(u(72.)).flex().justify_center();
        self.frame(top.child(name), left, right, buttons)
    }

    /// How far along a game this screen is: a night is before its day.
    fn along(&self) -> f32 {
        let Some(game) = self.game().filter(|_| !self.leaving) else {
            return 0.;
        };
        if let Some(setup) = game.setup() {
            return setup.plan.step as usize as f32;
        }
        let Some(state) = &game.state else {
            return 0.;
        };
        let day = state.base.day_number as usize;
        let along = match state.base.phase {
            Phase::Day => day * 200 + game.today.page(state) as usize,
            Phase::Night => day * 200 + 100 + game.row_at.unwrap_or(0),
        };
        along as f32
    }

    /// The parts most screens share: a row at the top, the wide left, the narrow
    /// right, and the buttons under it. What is new on the right comes from the
    /// side it is on in the row at the top.
    pub(super) fn frame(&self, top: Div, left: Div, right: Div, buttons: Div) -> Div {
        let turn = self.motion.turn("side", "", self.along(), ARRIVE);
        // After a sheet it is pushed back by the circle.
        let aside = self.motion.at("aside").unwrap_or(0.);
        let top = top.opacity(1. - aside);
        let right = right
            .relative()
            .left(u(26. * turn - 70. * aside))
            .opacity(((1. - turn.abs()) * 1.25).min(1.) * (1. - aside));
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(top.flex_none())
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .child(left.w(u(STAGE)).h_full().flex_none().relative())
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .h_full()
                            .flex()
                            .flex_col()
                            // It fits, but a long enough name or rule may not.
                            .child(right.id("side").flex_1().min_h_0().overflow_y_scroll())
                            .child(buttons.flex_none()),
                    ),
            )
    }
}
