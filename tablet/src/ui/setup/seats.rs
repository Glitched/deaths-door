//! Step 4: everyone sees their character, on the tablet or on their phone.

use deaths_door::routes::game::GameStateResponse;
use gpui::{Context, Div, Window, div, img, prelude::*};

use crate::qr::Code;

use super::super::circle::Seat;
use super::super::icons::{Scale, Tone};
use super::super::motion::{ARRIVE, LIGHT};
use super::super::theme::{
    self, BRIGHT, GOLD, MUTED, SIDE, TEXT, WHITE, WIDTH, balanced, blood, fit, headline, label,
    line, title, u,
};
use super::super::turn::{self, polish};
use super::super::{Act, App, marks};
use super::{Do, Handing, Setup};

impl Setup {
    /// Nothing secret shows until it is asked for.
    pub fn hide(&mut self) {
        self.roles = false;
        self.lifted = None;
        self.moved = None;
    }

    pub fn by_phone(&self) -> bool {
        self.phones
    }

    /// "Theo and Sam", on either side of a player.
    fn beside(&self, name: &str) -> String {
        let names = self.seating().names;
        let count = names.len();
        let seat = names.iter().position(|n| n == name).unwrap_or(0);
        let (before, after) = ((seat + count - 1) % count, (seat + 1) % count);
        format!("{} and {}", names[before], names[after])
    }
}

impl App {
    pub(super) fn render_seating(
        &mut self,
        state: &GameStateResponse,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let left = self.render_order(state, window, cx);
        let setup = self.setup();
        let (phones, roles) = (setup.phones, setup.roles);
        let total = setup.plan.players();
        let waiting = setup.plan.waiting();
        let next = waiting.first().filter(|_| !phones).cloned();

        let ways = [(false, "Pass the tablet"), (true, "On their phones")];
        let ways = ways.map(|(way, text)| {
            let on = way == phones;
            self.option(Act::Setup(Do::Phones(way)), on)
                .flex_1()
                .h(u(64.))
                .child(line(text, 21., if on { GOLD } else { 0xc9aeab }))
        });
        let who = (!phones).then(|| {
            let (head, say) = match &next {
                Some(next) => (next.as_str(), "Next to see their role"),
                None => ("Everyone", "Ready for the first night"),
            };
            div()
                .child(headline(head.to_string(), fit(head, 92., 390., window)))
                .child(line(say, 24., MUTED))
        });
        let seen = div()
            .flex()
            .items_end()
            .gap(u(14.))
            .child(line((total - waiting.len()).to_string(), 76., WHITE).line_height(u(84.)))
            .child(line(format!("of {total} have seen their role"), 26., BRIGHT).mb(u(12.)));
        let still = next.is_some().then(|| {
            let names = waiting.iter().map(|name| {
                let act = Act::Setup(Do::HandTo(name.clone()));
                (name.clone(), act, false)
            });
            div()
                .child(label(
                    "Still to look. Tap a name to go to them first.",
                    18.,
                    MUTED,
                ))
                .child(self.render_grid(names.collect(), window).mt(u(8.)))
        });
        let by_phone = phones.then(|| self.render_phones(state, &waiting, window));
        let right = div()
            .pt(u(20.))
            .pl(u(20.))
            .pr(u(32.))
            .flex()
            .flex_col()
            .gap(u(24.))
            .child(div().flex().gap(u(12.)).children(ways))
            .children(who)
            .child(seen)
            .children(still)
            .children(by_phone);

        let unseen = match waiting.len() {
            0 => "Everyone has seen their role".into(),
            1 => "1 player has not seen their role".into(),
            count => format!("{count} players have not seen their role"),
        };
        self.mean(format!("setup seats {next:?} {phones}"), cx);
        let buttons = match &next {
            Some(next) => {
                let text = format!("Hand the tablet to {next}");
                let size = fit(&text, 30., 390., window);
                div()
                    .child(
                        self.button(Act::Setup(Do::Begin))
                            .flex_col()
                            .h(u(92.))
                            .ml(u(20.))
                            .mr(u(32.))
                            .mb(u(20.))
                            .child(line("Begin the first night", 23., WHITE))
                            .child(label(unseen, 18., TEXT)),
                    )
                    .child(div().flex().child(self.main_button(
                        Act::Main,
                        text,
                        String::new(),
                        true,
                        size,
                    )))
            }
            None => {
                let ready = waiting.is_empty();
                div().flex().child(self.main_button(
                    Act::Main,
                    "Begin the first night",
                    unseen,
                    ready,
                    30.,
                ))
            }
        };
        let show = if roles { "Hide roles" } else { "Show roles" };
        let show = self.small_button(Act::Setup(Do::Roles), show);
        let top = self.setup_top(state, Some(show));
        div()
            .size_full()
            .relative()
            .child(self.frame(top, left, right, buttons))
            .children(self.render_lost())
    }

    /// Everyone in their seats, to drag to others.
    fn render_order(
        &mut self,
        state: &GameStateResponse,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let setup = self.setup();
        let seating = setup.seating().names;
        let seats = setup.plan.table.names.clone();
        let (drag, lifted, moved) = (
            setup.drag.clone(),
            setup.lifted.clone(),
            setup.moved.clone(),
        );
        let (roles, waiting) = (setup.roles, setup.plan.waiting());
        let next = waiting.first().filter(|_| !setup.phones).cloned();
        let held = drag
            .as_ref()
            .map(|drag| (seating[drag.to].clone(), drag.at));
        let layout = self.stage(seating.len());

        let (say, quiet, button) = match (&held, &lifted, &moved) {
            (Some((name, _)), ..) => (
                format!("{name} between {}", setup.beside(name)),
                false,
                None,
            ),
            (_, Some(name), _) => (
                format!("Drag {name}, or tap the seat to move them to"),
                false,
                Some((Do::PutDown, "Cancel")),
            ),
            (.., Some((name, _))) => (
                format!("{name} now sits between {}", setup.beside(name)),
                false,
                Some((Do::PutBack, "Undo")),
            ),
            _ => ("Drag a player to a new seat".into(), true, None),
        };
        let button = button.map(|(act, text)| self.small_button(Act::Setup(act), text).mt(u(14.)));

        let named = held.as_ref().map(|(name, _)| name).or(lifted.as_ref());
        let lit = named.or(next.as_ref()).cloned();
        let seat = lit
            .as_ref()
            .and_then(|n| seating.iter().position(|s| s == n));
        let pointing = seat
            .filter(|_| button.is_none())
            .and_then(|seat| layout.point_at(seat, seating.len(), &seating[seat], window));
        let hand = self.point(layout, pointing);

        let belong: Vec<(String, [f32; 2])> = seating
            .iter()
            .enumerate()
            .map(|(seat, name)| (name.clone(), layout.seat(seat, seating.len())))
            .collect();
        let at_finger = held.as_ref().map(|(name, at)| (name.as_str(), *at));
        let places = self.places(layout, &belong, at_finger);
        let shown = belong.into_iter().zip(places).map(|((name, _), at)| {
            let player = state.base.players.iter().find(|p| p.name == name);
            let player = player.filter(|_| roles);
            let evil = player.is_some_and(turn::is_evil);
            let icon = player.and_then(|player| {
                let truth = turn::character(&state.base, &player.true_character);
                let icon = truth.map_or(player.character.icon_path.clone(), |c| c.icon_path);
                let tone = if evil { Tone::Evil } else { Tone::Bone };
                self.icon(&icon, tone, Scale::Seat, cx)
            });
            let here = seats.iter().position(|n| *n == name).unwrap_or(0);
            let act = Act::Setup(Do::Seat(here));
            Seat {
                character: player.map(|p| polish(&p.true_character)),
                icon,
                evil,
                note: if waiting.contains(&name) {
                    "Not seen yet".into()
                } else {
                    String::new()
                },
                quiet_note: true,
                chosen: named == Some(&name),
                lit: lit.as_ref() == Some(&name),
                pressed: self.pressed(&act),
                act: Some(act),
                at: Some(at),
                name,
                ..Seat::default()
            }
        });
        let shown: Vec<Seat> = shown.collect();
        let middle = div()
            .absolute()
            .left(u(layout.centre[0] - 160.))
            .top(u(340.))
            .w(u(320.))
            .flex()
            .flex_col()
            .items_center()
            .child(title("Seats", 88.))
            .child(
                balanced(say, 22., if quiet { MUTED } else { WHITE }, 300., window)
                    .mt(u(10.))
                    .text_center(),
            )
            .children(button);
        div()
            .child(self.circle(layout, shown, window))
            .children(hand)
            .child(middle)
    }

    /// Where players look at their character, once phones can reach it.
    pub(super) fn reveal_page(&self) -> Option<String> {
        let url = self.game()?.tv_url.as_ref()?;
        Some(url.replace("/overlay", "/reveal"))
    }

    /// The code over the whole screen, to hold up to the table.
    pub(super) fn render_code(
        &mut self,
        page: &str,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Div {
        self.mean("reveal code".into(), cx);
        let address = page.trim_start_matches("http://").to_string();
        let size = fit(&address, 44., 1200., window);
        // It grows out of the small one that was tapped.
        const LARGE: [f32; 3] = [(WIDTH - 660.) / 2., 50., 660.];
        let part = self.motion.enter("code", "", ARRIVE.lasting(0.34));
        let from = self.code_from.map_or(LARGE, |small| {
            let [x, y] = theme::on_screen(small.origin, window);
            let [right, _] = theme::on_screen(small.bottom_right(), window);
            [x, y, right - x]
        });
        let [x, y, side] = [0, 1, 2].map(|i| from[i] + (LARGE[i] - from[i]) * part);
        let code = Code::new(page).map(|code| {
            let code = marks::code(code).absolute().left(u(x)).top(u(y));
            code.size(u(side))
        });
        let words = div()
            .flex()
            .flex_col()
            .items_center()
            .opacity(self.motion.enter_after(0.12, "address", "", LIGHT));
        div()
            .size_full()
            .relative()
            .pt(u(50. + 660.))
            .children(code)
            .child(
                words
                    .child(
                        line("Scan to see your role", 38., WHITE)
                            .mt(u(26.))
                            .line_height(u(48.)),
                    )
                    .child(line(address, size, TEXT).line_height(u(56.)))
                    .child(label("Tap anywhere to close", 19., MUTED).mt(u(14.))),
            )
            .child(self.targets.over(Act::Setup(Do::Code(false))))
    }

    fn render_phones(&self, state: &GameStateResponse, waiting: &[String], window: &Window) -> Div {
        const CODE: f32 = 136.;
        let on = state.base.should_reveal_roles;
        let page = match self.reveal_page() {
            Some(page) => {
                let code = Code::new(&page).map(|code| {
                    let large = self.targets.over(Act::Setup(Do::Code(true)));
                    let code = marks::code(code).size_full();
                    let code = div().relative().flex_none().size(u(CODE)).child(code);
                    code.child(large)
                });
                let address = page.trim_start_matches("http://").to_string();
                let room = SIDE - CODE - 18.;
                let size = fit(&address, 28., room, window);
                div()
                    .flex()
                    .items_center()
                    .gap(u(18.))
                    .children(code)
                    .child(
                        div()
                            .child(line("Players scan this", 24., WHITE))
                            .child(label("Tap it to make it larger", 18., MUTED))
                            .child(line(address, size, TEXT).mt(u(10.))),
                    )
            }
            None => div().child(balanced(
                "Join a Wi-Fi network, so that phones can reach the tablet.",
                24.,
                WHITE,
                SIDE,
                window,
            )),
        };
        let text = if on {
            "Hide roles on phones"
        } else {
            "Show roles on phones"
        };
        let show = self
            .option(Act::Setup(Do::ShowOnPhones(!on)), on)
            .h(u(76.))
            .child(line(text, 23., if on { GOLD } else { WHITE }));
        let names = &self.setup().plan.table.names;
        let names = names.iter().map(|name| {
            let seen = !waiting.contains(name);
            let act = Act::Setup(Do::Seen(name.clone(), !seen));
            (name.clone(), act, seen)
        });
        div()
            .flex()
            .flex_col()
            .gap(u(20.))
            .child(page)
            .child(show)
            .child(label(
                "Marked once they look. Tap a name to change it.",
                18.,
                MUTED,
            ))
            .child(self.render_grid(names.collect(), window).mt(u(-15.)))
    }

    /// The whole screen, for one player to see their character.
    pub(super) fn render_handing(
        &mut self,
        state: &GameStateResponse,
        handing: &Handing,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let name = &handing.to;
        self.mean(format!("hand {name} {}", handing.shown), cx);
        let screen = div().size_full().relative();
        let player = state.base.players.iter().find(|p| p.name == *name);
        let Some(player) = player.filter(|_| handing.shown) else {
            let size = fit(name, 200., 1240., window);
            let back = self.small_button(Act::Setup(Do::StopHanding), "Back to the table");
            let light = self.motion.enter("headline", name, LIGHT.lasting(0.3));
            return screen
                .child(
                    div()
                        .absolute()
                        .top(u(190.))
                        .left_0()
                        .w(u(WIDTH))
                        .flex()
                        .flex_col()
                        .items_center()
                        .child(
                            div()
                                .h(u(230.))
                                .flex()
                                .items_center()
                                .child(blood(name.clone(), size).opacity(light)),
                        )
                        .child(
                            line("Make sure nobody else can see the screen.", 32., TEXT).mt(u(16.)),
                        )
                        .child(div().mt(u(56.)).w(u(456.)).flex().child(self.main_button(
                            Act::Main,
                            "Show my role",
                            String::new(),
                            true,
                            30.,
                        ))),
                )
                .child(back.absolute().right(u(32.)).top(u(11.)));
        };

        // What they believe they are, which the Drunk and the Lunatic don't know
        // isn't so.
        let character = &player.character;
        let evil = turn::is_evil_character(character);
        let icon = self.icon(&character.icon_path, Tone::Card { evil }, Scale::Card, cx);
        let head = format!("You are the {}", polish(&character.name));
        let side = if evil { "You are evil" } else { "You are good" };
        let rule = polish(&character.description).replace(['[', ']'], "");
        let then = match self.setup().plan.after(name) {
            Some(next) => format!("Then pass the tablet to {next}"),
            None => "Then give the tablet back".into(),
        };
        // Everyone else's eyes are open, so it is only as large as whoever holds
        // the tablet needs, and low, where they hide it. Nothing about it may
        // look different for an evil player.
        const ROLE: f32 = 456.;
        const ICON: f32 = 64.;
        let icon = icon.map(|icon| {
            let icon = img(icon).absolute().opacity(0.7);
            let icon = icon.left(u(-ICON / 4.)).top(u(-ICON / 4.));
            icon.size(u(ICON * 1.5))
        });
        let role = div()
            .flex()
            .flex_col()
            .items_center()
            .opacity(self.motion.enter("role", name, LIGHT.lasting(0.24)))
            .child(div().relative().size(u(ICON)).flex_none().children(icon))
            .child(line(head.clone(), fit(&head, 28., ROLE, window), TEXT).mt(u(14.)))
            .child(label(side, 20., TEXT).mt(u(2.)))
            .child(
                balanced(rule, 20., TEXT, ROLE, window)
                    .mt(u(12.))
                    .text_center(),
            );
        screen.child(
            div()
                .absolute()
                .left(u((WIDTH - ROLE) / 2.))
                .bottom_0()
                .w(u(ROLE))
                .child(role.h(u(330.)))
                .child(div().flex().child(self.main_button(
                    Act::Main,
                    "Hide my role",
                    then,
                    true,
                    30.,
                ))),
        )
    }
}
