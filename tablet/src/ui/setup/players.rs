//! Step 2: who is playing, and in which seat.

use deaths_door::routes::game::GameStateResponse;
use gpui::{Context, Div, Window, div, img, prelude::*, rgb};

use super::super::motion::{Drawn, HAND, LIGHT};
use super::super::plan::{FEWEST, MOST, split, type_name};
use super::super::theme::{
    EVIL, GOLD, MUTED, SIDE, SPENT, TEXT, WARNING, WHITE, fit, fit_label, in_rows, label, line,
    title, u,
};
use super::super::{Act, App, marks};
use super::Do;

impl App {
    pub(super) fn render_players(
        &mut self,
        state: &GameStateResponse,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let left = self.render_table(window);
        let right = self.render_names(window, cx);
        let (players, empty) = {
            let table = &self.setup().plan.table;
            (table.names.len(), table.seats - table.names.len())
        };
        self.mean("setup players".into(), cx);
        let buttons = if players < FEWEST {
            let note = format!("Add {} more. A game needs at least 5.", FEWEST - players);
            self.idle_button("Choose characters")
                .child(label(note, 18., 0xc9aeab))
        } else {
            let mut note = format!("{players} players");
            if empty > 0 {
                let seats = if empty == 1 { "seat" } else { "seats" };
                note += &format!(", {empty} {seats} still empty");
            }
            let main = self.main_button(Act::Main, "Choose characters", note, empty == 0, 30.);
            div().flex().child(main)
        };
        div()
            .size_full()
            .relative()
            .child(self.frame(self.setup_top(state, None), left, right, buttons))
            .children(self.render_lost())
    }

    /// The numbered seats. The hand shows whose is next.
    fn render_table(&self, window: &Window) -> Div {
        let setup = self.setup();
        let seating = setup.seating();
        let (drag, changing) = (setup.drag.clone(), setup.changing);
        let (count, ring) = (seating.names.len(), setup.ring());
        let empty = ring - count;
        let layout = self.stage(ring).around([196., 176.]);
        let held = drag
            .as_ref()
            .map(|drag| (seating.names[drag.to].clone(), drag.at));

        let aim = match (&drag, changing) {
            (Some(drag), _) => Some(drag.to),
            (_, Some(seat)) => Some(seat),
            _ => (empty > 0).then_some(count),
        };
        let name = |seat: usize| seating.names.get(seat).map_or("", String::as_str);
        let pointing = aim.and_then(|seat| layout.point_at(seat, ring, name(seat), window));
        let hand = self.point(layout, pointing);
        let lamp = aim.map(|seat| {
            let [x, y] = layout.seat(seat, ring);
            let x = self.motion.follow("lamp x", "", x, HAND.to_within(0.1));
            let y = self.motion.follow("lamp y", "", y, HAND.to_within(0.1));
            img(self.icons.glow.clone())
                .absolute()
                .left(u(x - 150.))
                .top(u(y - 128.))
                .w(u(300.))
                .h(u(256.))
        });

        let belong: Vec<(String, [f32; 2])> = seating
            .names
            .iter()
            .enumerate()
            .map(|(seat, name)| (name.clone(), layout.seat(seat, ring)))
            .collect();
        let held = held.as_ref().map(|(name, at)| (name.as_str(), *at));
        let places = self.places(layout, &belong, held);

        // Everyone keeps the seat they have in the plan until the drag ends.
        let seats = &self.setup().plan.table.names;
        let new = self.motion.is_new("table", "");
        let mut taken = Vec::new();
        for ((name, _), [x, y]) in belong.iter().zip(places) {
            let here = seats.iter().position(|n| n == name).unwrap_or(0);
            let number = seating.names.iter().position(|n| n == name).unwrap_or(0) + 1;
            let lifted = held.is_some_and(|(held, _)| held == name);
            let on = lifted || changing == Some(here);
            let act = Act::Setup(Do::Seat(here));
            let color = match (on, self.pressed(&act)) {
                (true, _) => GOLD,
                (_, true) => WHITE,
                _ => 0xe3cbc8,
            };
            let [w, h] = layout.touch_area(here, ring);
            let room = if ring > 12 { 126. } else { 152. };
            let circled = self.ring(name, on);
            let light = self.motion.enter_unless(new, "sat", name, LIGHT);
            let name = line(name.clone(), fit(name, 32., room, window).max(15.), color)
                .relative()
                .line_height(u(42.))
                .children(circled.map(|ring| {
                    let ring = ring.left(u(-26.)).right(u(-26.));
                    ring.top(u(-5.)).h(u(52.))
                }));
            let seat = div()
                .absolute()
                .left(u(x - w / 2.))
                .top(u(y - h / 2.))
                .w(u(w))
                .h(u(h))
                .flex()
                .justify_center()
                .child(self.targets.over(act))
                .child(
                    div()
                        .absolute()
                        .top(u(h / 2. - 49.))
                        .opacity(light)
                        .flex()
                        .flex_col()
                        .items_center()
                        .child(label(number.to_string(), 20., MUTED).line_height(u(28.)))
                        .child(name),
                );
            taken.push((lifted, seat));
        }
        // Whoever is being dragged is over everyone else.
        taken.sort_by_key(|(lifted, _)| *lifted);
        let gaps = (count..ring).map(|seat| {
            let [x, y] = layout.seat(seat, ring);
            let next = seat == count && changing.is_none() && drag.is_none();
            let color = if next { WHITE } else { SPENT };
            div()
                .absolute()
                .left(u(x - 70.))
                .top(u(y - 49.))
                .w(u(140.))
                .flex()
                .flex_col()
                .items_center()
                .child(label((seat + 1).to_string(), 20., color).line_height(u(28.)))
                .child(
                    marks::underline(color, Drawn::WHOLE)
                        .mt(u(26.))
                        .w(u(84.))
                        .h(u(8.)),
                )
        });

        let say = match &drag {
            Some(drag) => format!("{} to seat {}", seating.names[drag.to], drag.to + 1),
            None if empty > 0 => format!("{count} of {ring} seated"),
            None => format!("{count} players"),
        };
        let can_close = count >= FEWEST && empty > 0 && changing.is_none() && drag.is_none();
        let close = can_close.then(|| {
            let text = match empty {
                1 => "Remove the empty seat".to_string(),
                _ => format!("Remove {empty} empty seats"),
            };
            self.button(Act::Setup(Do::CloseUp))
                .mt(u(14.))
                .h(u(50.))
                .px(u(18.))
                .child(label(text, 19., TEXT))
        });
        let middle = div()
            .absolute()
            .left(u(290.))
            .top(u(300.))
            .w(u(320.))
            .flex()
            .flex_col()
            .items_center()
            .child(title("Who is", 72.).line_height(u(72.)))
            .child(title("playing?", 72.).line_height(u(72.)))
            .child(line(say, 22., MUTED).mt(u(14.)))
            .children(close);
        div()
            .children(lamp)
            .children(hand)
            .child(middle)
            .children(gaps)
            .children(taken.into_iter().map(|(_, seat)| seat))
    }

    fn render_names(&self, window: &Window, cx: &Context<Self>) -> Div {
        let setup = self.setup();
        let names = &setup.plan.table.names;
        let count = names.len();
        let changing = setup.changing;
        let hint = match changing {
            Some(seat) => format!("New name for seat {}", seat + 1),
            None if count >= MOST => "All 15 seats are full".into(),
            None => format!("Name for seat {}", count + 1),
        };
        let enter = if changing.is_some() { "Save" } else { "Add" };
        let entry = div()
            .flex()
            .gap(u(12.))
            .child(self.render_field(&setup.field, Act::Setup(Do::Field), hint, 288., window, cx))
            .child(
                self.button(Act::Setup(Do::Enter))
                    .w(u(104.))
                    .h(u(72.))
                    .child(line(enter, 23., WHITE)),
            );

        let (say, color) = match (&setup.problem, changing) {
            (Some(problem), _) => (problem.clone(), WARNING),
            (_, Some(seat)) => (format!("Changing seat {}", seat + 1), MUTED),
            _ if count == 0 => ("Start on your left and go clockwise".into(), MUTED),
            _ => ("Last seated".into(), MUTED),
        };
        let last = match changing {
            Some(seat) => names[seat].clone(),
            None => {
                // The last three, or fewer when they are long.
                let mut from = count.saturating_sub(3);
                while count - from > 1
                    && super::super::theme::width(&names[from..].join(", "), 32., window) > SIDE
                {
                    from += 1;
                }
                names[from..].join(", ")
            }
        };
        let status = div()
            .mt(u(10.))
            .h(u(66.))
            .child(
                label(say.clone(), fit_label(&say, 18., SIDE, window), color).line_height(u(25.)),
            )
            .child(line(last.clone(), fit(&last, 32., SIDE, window), WHITE).line_height(u(40.)));

        let panel = match changing {
            Some(seat) => self.render_changing(seat, count),
            None => self.render_regulars(window),
        };
        let counts = (count >= FEWEST).then(|| {
            let counts = split(count).into_iter().enumerate().map(|(kind, count)| {
                let evil = kind > 1;
                let color = if evil { EVIL } else { TEXT };
                div()
                    .child(line(count.to_string(), 76., WHITE).line_height(u(84.)))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(u(6.))
                            .children(
                                evil.then(|| marks::horns(EVIL).w(u(17.)).h(u(12.)).flex_none()),
                            )
                            .child(
                                label(type_name(kind, count), 20., color)
                                    .when(evil, |name| name.italic()),
                            ),
                    )
            });
            div()
                .child(label(format!("Characters for {count} players"), 18., MUTED))
                .child(div().mt(u(4.)).flex().justify_between().children(counts))
        });
        let last = setup.regulars.last.len();
        let last = (count == 0 && last > 0).then(|| {
            self.button(Act::Setup(Do::LastGame))
                .w_full()
                .h(u(76.))
                .child(line(format!("Seat the {last} from last game"), 23., TEXT))
        });
        div()
            .pt(u(20.))
            .pl(u(20.))
            .pr(u(32.))
            .child(entry)
            .child(status)
            .child(div().mt(u(14.)).h(u(276.)).child(panel))
            .child(div().mt(u(52.)).children(counts).children(last))
    }

    fn render_regulars(&self, window: &Window) -> Div {
        let setup = self.setup();
        let names = &setup.regulars.names;
        if names.is_empty() {
            return div();
        }
        let names = names.iter().map(|name| {
            let act = Act::Setup(Do::Regular(name.clone()));
            let seated = setup.plan.table.seat(name).is_some();
            (name.clone(), act, seated)
        });
        div()
            .child(label("Regulars", 18., MUTED))
            .child(self.render_grid(names.collect(), window).mt(u(5.)))
    }

    /// Names to tap, in as many columns as the longest allows. Those that are
    /// done are dark.
    pub(super) fn render_grid(&self, names: Vec<(String, Act, bool)>, window: &Window) -> Div {
        const GAP: f32 = 12.;
        let widest = names
            .iter()
            .map(|(name, ..)| super::super::theme::width(name, 17., window))
            .fold(0., f32::max);
        let cell = |columns: usize| (SIDE - GAP * (columns - 1) as f32) / columns as f32;
        let columns = [4, 3, 2].into_iter().find(|c| cell(*c) - 10. >= widest);
        // Five rows at most.
        let columns = columns.unwrap_or(2).max(names.len().div_ceil(5));
        let rows = names.len().div_ceil(columns);
        let (height, gap) = if rows > 4 { (42., 7.) } else { (54., 10.) };
        let cell = cell(columns);
        let names = names.into_iter().map(|(name, act, done)| {
            let size = fit(&name, 21., cell - 8., window).max(14.);
            self.button(act)
                .w(u(cell))
                .h(u(height))
                .overflow_hidden()
                .when(done, |button| button.bg(rgb(super::super::theme::GROUND)))
                .child(line(name, size, if done { SPENT } else { WHITE }))
        });
        div().flex().flex_col().gap(u(gap)).children(
            in_rows(columns, names.collect())
                .into_iter()
                .map(|r| r.gap(u(GAP))),
        )
    }

    fn render_changing(&self, seat: usize, count: usize) -> Div {
        let along = |by: isize, text: &'static str| {
            let to = (seat as isize + by).rem_euclid(count as isize) + 1;
            self.button(Act::Setup(Do::Along(by)))
                .flex_col()
                .child(line(text, 23., WHITE))
                .child(label(format!("To seat {to}"), 18., TEXT))
        };
        let plain =
            |act: Do, text: &'static str| self.button(Act::Setup(act)).child(line(text, 23., TEXT));
        let buttons = [
            along(-1, "Move earlier"),
            along(1, "Move later"),
            plain(Do::Remove, "Remove"),
            plain(Do::CloseSeat, "Close"),
        ];
        let buttons = buttons.map(|button| button.w(u(196.)).h(u(76.)));
        div().flex().flex_col().gap(u(12.)).children(
            in_rows(2, buttons.into())
                .into_iter()
                .map(|r| r.gap(u(12.))),
        )
    }
}
