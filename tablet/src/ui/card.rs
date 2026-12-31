//! What a player is shown, large enough to read across a table, and the covers
//! that keep everyone from seeing the rest.

use gpui::{Context, Div, FontWeight, IntoElement, Window, div, img, prelude::*, rgb};

use super::icons::{Scale, Tone};
use super::motion::{ARRIVE, SEAT};
use super::theme::{BRIGHT, HEIGHT, MAIN, MAIN_PRESSED, WHITE, WIDTH, fit, label, line, title, u};
use super::turn::{self, Face, Part};
use super::{Act, App, marks};

const DIM: u32 = 0xc9aeab;

impl App {
    /// A card, `scale` times its full size.
    pub(super) fn render_face(
        &mut self,
        face: &Face,
        scale: f32,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let card = div()
            .w(u(WIDTH * scale))
            .h(u(HEIGHT * scale))
            .pt(u(24. * scale))
            .pb(u(100. * scale))
            .flex()
            .flex_col()
            .items_center()
            .justify_center();
        let parts = match face {
            Face::Card(parts) => parts,
            Face::Grimoire => return card.child(line("The Grimoire", 150. * scale, BRIGHT)),
        };
        // A lone word can be as tall as the card, so shrink a stack to fit.
        let height: f32 = parts.iter().map(|part| part_height(part, window)).sum();
        let scale = scale * (820. / height).min(1.);
        let words = |text: &str, size: f32, color: u32| {
            line(text.to_string(), size * scale, color).line_height(u(size * 1.12 * scale))
        };
        card.children(parts.iter().map(|part| match part {
            Part::Text {
                text,
                size,
                bright,
                gap,
            } => {
                let size = fit(text, *size, 1240., window);
                let color = if *bright { BRIGHT } else { DIM };
                words(text, size, color).mt(u(gap * scale))
            }
            Part::Characters {
                characters,
                icon,
                size,
                gap,
            } => {
                let width = match characters.len() {
                    1 => 1276.,
                    2 => 560.,
                    many => (1276. / many as f32).min(400.),
                };
                // All alike, so that none stands out.
                let sizes = characters.iter();
                let sizes = sizes.map(|c| fit(&c.name, *size, width - 24., window));
                let size = sizes.fold(*size, f32::min);
                let icon = icon.min(width * 0.8);
                let pictures = characters.iter().map(|character| {
                    let tone = Tone::Card {
                        evil: turn::is_evil_character(character),
                    };
                    let image = self.icon(&character.icon_path, tone, Scale::Card, cx);
                    let picture = image.map(|image| {
                        img(image)
                            .absolute()
                            .left(u(-icon * scale / 4.))
                            // The art sits high in its picture.
                            .top(u(-icon * scale / 10.))
                            .size(u(icon * scale * 1.5))
                            .opacity(0.8)
                    });
                    div()
                        .w(u(width * scale))
                        .flex()
                        .flex_col()
                        .items_center()
                        .child(div().relative().size(u(icon * scale)).children(picture))
                        .child(words(&character.name, size, BRIGHT).mt(u(16. * scale)))
                });
                div().mt(u(gap * scale)).flex().children(pictures)
            }
        }))
    }

    /// A card for a player. It has no controls, and nothing but a hold in the
    /// middle closes it.
    pub(super) fn render_card(
        &mut self,
        face: &Face,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let shown = match face {
            Face::Card(_) => self.render_face(face, 1., window, cx),
            Face::Grimoire => self.render_grimoire(window, cx),
        };
        let held = self.held(&Act::Card, cx);
        if held.is_some() {
            self.motion.stir();
        }
        let part = self.motion.enter("face", "", ARRIVE.lasting(0.36));
        // It goes as the hold goes on, and comes back when that is given up.
        let gone = held.map_or(0., |at| 0.2 + 0.6 * at);
        let gone = self.motion.follow("gone", "", gone, SEAT.to_within(0.01));
        div()
            .size_full()
            .relative()
            .child(
                div()
                    .relative()
                    .size_full()
                    .top(u(16. * (1. - part)))
                    .opacity(1. - gone.clamp(0., 1.))
                    .child(shown),
            )
            .children(held.map(|at| {
                marks::dial(at, 10., BRIGHT)
                    .absolute()
                    .left(u(573.))
                    .top(u(356.))
                    .size(u(210.))
            }))
            .child(
                div()
                    .absolute()
                    .left_0()
                    .right_0()
                    .bottom(u(34.))
                    .flex()
                    .justify_center()
                    .child(label(
                        "Storyteller: hold the middle to close",
                        19.,
                        0xa88c89,
                    )),
            )
            .child(
                div()
                    .absolute()
                    .left(u(217.))
                    .top(u(125.))
                    .w(u(922.))
                    .h(u(672.))
                    .child(self.targets.over(Act::Card)),
            )
    }

    /// Everything, for the Spy: the circle with characters and reminders.
    fn render_grimoire(&mut self, window: &Window, cx: &mut Context<Self>) -> Div {
        let Some(state) = self.game().and_then(|game| game.state.clone()) else {
            return div();
        };
        let mut seats = self.seats(&state.base, cx);
        for (seat, player) in seats.iter_mut().zip(&state.base.players) {
            seat.act = None;
            // The Spy sees every reminder, by its whole name.
            seat.note.clear();
            seat.effects = player.reminders.iter().map(|r| r.name.clone()).collect();
            seat.whole = true;
        }
        let layout = self.stage(seats.len());
        div().size_full().relative().child(
            div()
                .absolute()
                .left(u((WIDTH - super::theme::STAGE) / 2.))
                .top(u(24.))
                .w(u(super::theme::STAGE))
                .h(u(888.))
                .child(self.circle(layout, seats, window)),
        )
    }

    /// Black between a card and the circle, which the player mustn't see.
    pub(super) fn render_asleep(&self, wake: &[String], more: bool, window: &Window) -> Div {
        let text = match wake {
            _ if more => "Next card".to_string(),
            [_, _, ..] => "Put them to sleep".to_string(),
            _ => format!("Put {} to sleep", turn::list(wake)),
        };
        let fill = if self.pressed(&Act::ToSleep) {
            MAIN_PRESSED
        } else {
            MAIN
        };
        div()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .child(
                self.button(Act::ToSleep)
                    .w(u(460.))
                    .h(u(140.))
                    .bg(rgb(fill))
                    .child(
                        line(text.clone(), fit(&text, 38., 410., window), WHITE)
                            .font_weight(FontWeight::MEDIUM),
                    ),
            )
    }

    /// Nothing to see, until it is held.
    pub(super) fn render_cover(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let held = self.held(&Act::Covered, cx);
        if held.is_some() {
            self.motion.stir();
        }
        div()
            .size_full()
            .relative()
            .child(
                div()
                    .absolute()
                    .top(u(150.))
                    .left_0()
                    .right_0()
                    .flex()
                    .justify_center()
                    .child(title("Death’s Door", 120.)),
            )
            .child(
                div()
                    .absolute()
                    .left(u(528.))
                    .top(u(390.))
                    .size(u(300.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(marks::dial(1., 2., 0x4a1512).absolute().inset(u(7.)))
                    .children(held.map(|at| marks::dial(at, 8., BRIGHT).absolute().inset(u(4.))))
                    .child(line("Hold to open", 28., super::theme::TEXT))
                    .child(self.targets.over(Act::Covered)),
            )
    }
}

fn part_height(part: &Part, window: &Window) -> f32 {
    match part {
        Part::Text {
            text, size, gap, ..
        } => gap + fit(text, *size, 1240., window) * 1.12,
        Part::Characters {
            icon, size, gap, ..
        } => gap + icon + 16. + size * 1.12,
    }
}
