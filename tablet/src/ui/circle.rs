//! The circle of players. Seat 1 is at the bottom, just left of six o'clock,
//! and seats run clockwise.

use std::f32::consts::TAU;
use std::sync::Arc;

use gpui::{Div, FontWeight, IntoElement, RenderImage, Window, div, img, prelude::*, rgb};

use super::marks::{self, Oval, Pointing};
use super::motion::{LIGHT, Motion, PEN, RAISE, ROOM, SLASH};
use super::theme::{self, GOLD, MUTED, RED, SPENT, WHITE, fit, line, u};
use super::touch::Targets;
use super::turn::{brief, polish, short};
use super::{Act, App, icons::Icons};

/// How seats are laid out in an area, in design units.
#[derive(Clone, Copy, Debug)]
pub struct Layout {
    pub centre: [f32; 2],
    radius: [f32; 2],
    /// Below 1 it is squarer, to use the corners.
    power: f32,
    pub icon: f32,
    name: f32,
    name_width: f32,
    name_height: f32,
    small: f32,
    small_height: f32,
    touch: [f32; 2],
    /// From the top of the icon to the seat's middle.
    up: f32,
    /// The least room between the hand and the middle's text, across and down.
    clear: [f32; 2],
    /// The size of the phase in the middle.
    title: f32,
}

impl Layout {
    /// For the wide left part of most screens.
    pub fn stage(players: usize) -> Self {
        let mut layout = if players > 12 {
            Self {
                centre: [450., 436.],
                radius: [366., 372.],
                power: 1.,
                icon: 50.,
                name: 26.,
                name_width: 126.,
                name_height: 34.,
                small: 16.,
                small_height: 19.,
                touch: [140., 132.],
                up: 66.,
                clear: [204., 114.],
                title: 88.,
            }
        } else {
            Self {
                centre: [450., 416.],
                radius: [350., 344.],
                power: 1.,
                icon: 60.,
                name: 32.,
                name_width: 150.,
                name_height: 42.,
                small: 17.,
                small_height: 21.,
                touch: [160., 152.],
                up: 81.,
                clear: [204., 114.],
                title: 88.,
            }
        };
        // An odd number puts a seat right at the top.
        if players < 12 {
            layout.centre[1] += 12.;
        }
        layout
    }

    /// For the narrower circle beside a player's sheet.
    pub fn beside_sheet(players: usize) -> Self {
        let small = players > 12;
        let pick = |large, few| if small { few } else { large };
        Self {
            centre: [310., 462.],
            radius: [232., 376.],
            power: pick(1., 0.8),
            icon: pick(50., 36.),
            name: pick(28., 20.),
            name_width: pick(114., 86.),
            name_height: pick(38., 26.),
            small: pick(16., 14.),
            small_height: pick(20., 17.),
            touch: [pick(120., 92.), pick(132., 96.)],
            up: pick(66., 48.),
            clear: [150., 108.],
            title: 74.,
        }
    }

    /// Moved down the screen, or up.
    fn down(mut self, by: f32) -> Self {
        self.centre[1] += by;
        self
    }

    /// `part` of the way to another.
    fn towards(&self, to: &Self, part: f32) -> Self {
        let mix = |from: f32, to: f32| from + (to - from) * part;
        let both = |from: [f32; 2], to: [f32; 2]| [mix(from[0], to[0]), mix(from[1], to[1])];
        // Letters are drawn anew for each size, so there are only a few.
        let text = |from, to| (mix(from, to) * 2.).round() / 2.;
        Self {
            centre: both(self.centre, to.centre),
            radius: both(self.radius, to.radius),
            power: mix(self.power, to.power),
            icon: mix(self.icon, to.icon),
            name: text(self.name, to.name),
            name_width: mix(self.name_width, to.name_width),
            name_height: mix(self.name_height, to.name_height),
            small: text(self.small, to.small),
            small_height: mix(self.small_height, to.small_height),
            touch: both(self.touch, to.touch),
            up: mix(self.up, to.up),
            clear: both(self.clear, to.clear),
            title: text(self.title, to.title),
        }
    }

    /// With more text in the middle than usual, which the hand keeps clear of.
    pub fn around(self, clear: [f32; 2]) -> Self {
        Self { clear, ..self }
    }

    /// The middle of a seat, from 0.
    pub fn seat(&self, seat: usize, players: usize) -> [f32; 2] {
        let angle = TAU / 4. + (seat as f32 + 0.5) * TAU / players.max(1) as f32;
        let bend = |v: f32| v.signum() * v.abs().powf(self.power);
        [
            self.centre[0] + self.radius[0] * bend(angle.cos()),
            self.centre[1] + self.radius[1] * bend(angle.sin()),
        ]
    }

    /// A place as an angle round the table and a part of the way out to it.
    pub fn round(&self, [x, y]: [f32; 2]) -> [f32; 2] {
        let across = (x - self.centre[0]) / self.radius[0];
        let down = (y - self.centre[1]) / self.radius[1];
        [down.atan2(across), across.hypot(down)]
    }

    /// The other way round.
    pub fn place(&self, [angle, out]: [f32; 2]) -> [f32; 2] {
        [
            self.centre[0] + self.radius[0] * out * angle.cos(),
            self.centre[1] + self.radius[1] * out * angle.sin(),
        ]
    }

    /// How large each seat's touch area is: it stops halfway to the next seat.
    pub fn touch_area(&self, seat: usize, players: usize) -> [f32; 2] {
        let [w, h] = self.touch;
        let [x, y] = self.seat(seat, players);
        let mut area = [w, h];
        for other in (0..players).filter(|other| *other != seat) {
            let [ox, oy] = self.seat(other, players);
            let (dx, dy) = ((x - ox).abs(), (y - oy).abs());
            if dx >= w || dy >= h {
                continue;
            }
            if dx / w > dy / h {
                area[0] = area[0].min(dx.floor());
            } else {
                area[1] = area[1].min(dy.floor());
            }
        }
        area
    }

    /// The seat nearest to a place.
    pub fn seat_at(&self, [x, y]: [f32; 2], players: usize) -> Option<usize> {
        let away = |seat: &usize| {
            let [sx, sy] = self.seat(*seat, players);
            (sx - x).hypot(sy - y)
        };
        (0..players).min_by(|a, b| away(a).total_cmp(&away(b)))
    }

    /// The oval round the clock.
    pub fn clock(&self) -> Oval {
        Oval {
            centre: self.centre,
            radius: [258., 226.],
        }
    }

    /// The oval round a count, which leaves room for raised hands outside it.
    pub fn count(&self) -> Oval {
        let [x, y] = self.centre;
        Oval {
            centre: [x, y + 8.],
            radius: [226., 212.],
        }
    }

    /// Point the hand at the seat of `name`, stopping short of its text. `None`
    /// when there is no room for it.
    pub fn point_at(
        &self,
        seat: usize,
        players: usize,
        name: &str,
        window: &Window,
    ) -> Option<Pointing> {
        let size = fit(name, self.name, self.name_width, window);
        let half = theme::width(name, size, window) / 2.;
        let [x, y] = self.seat(seat, players);
        let (dx, dy) = (x - self.centre[0], y - self.centre[1]);
        let away = dx.hypot(dy);
        let (across, down) = ((dx.abs() / away).max(0.01), (dy.abs() / away).max(0.01));
        let stop = (76_f32.max(half + 14.) / across).min(if dy > 0. { 90. } else { 82. } / down);
        let start = 1. / (across / self.clear[0]).hypot(down / self.clear[1]);
        let reach = away - stop;
        let size = ((reach - start) / 100.).min(1.15);
        (size > 0.45).then_some(Pointing {
            angle: dy.atan2(dx),
            reach,
            size,
        })
    }
}

/// One player as the screen shows them.
#[derive(Clone, Default)]
pub struct Seat {
    pub name: String,
    /// Their character, on screens where it is safe to show.
    pub character: Option<String>,
    pub icon: Option<Arc<RenderImage>>,
    pub evil: bool,
    pub note: String,
    /// The note is only something to know, so it is quieter.
    pub quiet_note: bool,
    /// Reminders, on screens where it is safe to show them.
    pub effects: Vec<String>,
    /// Show every reminder by its whole name, however small that gets.
    pub whole: bool,
    pub dead: bool,
    pub chosen: bool,
    /// Up for a vote.
    pub nominated: bool,
    /// Their hand is up.
    pub hand: bool,
    /// Can't be tapped now, or didn't vote.
    pub dim: bool,
    /// Not one of those to choose from, even if they are awake.
    pub barred: bool,
    /// Awake now, or whose sheet is open.
    pub lit: bool,
    pub pressed: bool,
    pub act: Option<Act>,
    /// Where it is drawn, when it isn't at its place.
    pub at: Option<[f32; 2]>,
}

impl App {
    /// How far the circle has made room for a sheet, from 0 to 1.
    pub(super) fn aside(&self, open: bool) -> f32 {
        let to = f32::from(u8::from(open));
        self.motion.follow("aside", "", to, ROOM)
    }

    /// Where everyone sits on most screens, or on the way back there.
    pub(super) fn stage(&self, players: usize) -> Layout {
        // A sheet has no row at the top.
        let beside = Layout::beside_sheet(players).down(-theme::TOP);
        Layout::stage(players).towards(&beside, self.aside(false))
    }

    /// The same beside a sheet.
    pub(super) fn beside_sheet(&self, players: usize) -> Layout {
        let stage = Layout::stage(players).down(theme::TOP);
        stage.towards(&Layout::beside_sheet(players), self.aside(true))
    }

    pub(super) fn circle(&self, layout: Layout, shown: Vec<Seat>, window: &Window) -> Div {
        seats(
            layout,
            shown,
            &self.icons,
            &self.targets,
            &self.motion,
            window,
        )
    }
}

/// Every seat, and light behind the lit ones. Fills its parent.
fn seats(
    layout: Layout,
    seats: Vec<Seat>,
    icons: &Icons,
    targets: &Targets,
    motion: &Motion,
    window: &Window,
) -> Div {
    let players = seats.len();
    let lamps: Vec<_> = seats
        .iter()
        .enumerate()
        .map(|(i, seat)| (i, seat, motion.fade("lamp", &seat.name, seat.lit, LIGHT)))
        .filter(|(.., light)| *light > 0.)
        .map(|(i, seat, light)| {
            let [x, y] = seat.at.unwrap_or_else(|| layout.seat(i, players));
            img(icons.glow.clone())
                .absolute()
                .left(u(x - 150.))
                .top(u(y - 126.))
                .w(u(300.))
                .h(u(256.))
                .opacity(light)
        })
        .collect();
    let seats = seats.into_iter().enumerate().map(|(i, seat)| {
        let [x, y] = seat.at.unwrap_or_else(|| layout.seat(i, players));
        let [w, h] = layout.touch_area(i, players);
        let target = seat.act.clone().map(|act| targets.over(act));
        div()
            .absolute()
            .left(u(x - w / 2.))
            .top(u(y - h / 2.))
            .w(u(w))
            .h(u(h))
            .children(target)
            .child(
                render(&layout, seat, motion, window)
                    .absolute()
                    .left(u(w / 2. - 100.))
                    .top(u(h / 2. - layout.up)),
            )
    });
    div().absolute().inset_0().children(lamps).children(seats)
}

/// Between two reminders in a row.
const GAP: f32 = 8.;

fn render(layout: &Layout, seat: Seat, motion: &Motion, window: &Window) -> Div {
    let who = seat.name.as_str();
    // Only what is new on somebody who was there already comes in by itself.
    let new = motion.is_new("seat", who);
    let enter = |kind, what: String| motion.enter_unless(new, kind, what, LIGHT);
    let (notes, note_size) = notes(&seat, layout, window);
    // Without characters in between, neighbours leave a little more room.
    let more = if seat.character.is_none() { 18. } else { 0. };
    let (name, size) = shorten(&seat.name, layout, layout.name_width + more, window);
    let color = if seat.nominated {
        0xff4a3c
    } else if seat.chosen {
        GOLD
    } else if seat.barred {
        SPENT
    } else if seat.lit || seat.pressed || seat.hand {
        WHITE
    } else if seat.dead {
        theme::DEAD
    } else if seat.dim {
        0x9a7a77
    } else {
        0xe3cbc8
    };
    let fade = match (seat.dead && !seat.lit, seat.lit || seat.chosen) {
        _ if seat.barred => 0.3,
        (true, _) => 0.4,
        (false, true) => 1.,
        (false, false) => 0.85,
    };
    // The icon makes room for more than one row, so no seat runs into the next.
    let row_height = (note_size * 1.15).round();
    let more_rows = notes.len().saturating_sub(1) as f32 * row_height;
    let part = (1. - more_rows / layout.icon).max(0.4);
    let icon = layout.icon * motion.follow("icon size", who, part, ROOM);
    let fade = motion.follow("icon light", who, fade, ROOM);
    let height = layout.name_height;
    let picture = seat.icon.map(|image| {
        let fade = fade * enter("icon", seat.name.clone());
        img(image)
            .absolute()
            .left(u(-icon / 4.))
            .top(u(-icon / 4.))
            .size(u(icon * 1.5))
            .opacity(fade)
    });
    // In the place of the icon, which isn't shown where hands are.
    let raised = motion.follow("raised", who, f32::from(u8::from(seat.hand)), RAISE);
    let hand = (raised > 0.02).then(|| {
        let part = |size: f32| u(size * icon / 60.);
        let hand = marks::raised().size_full();
        div()
            .absolute()
            .left(part(5.))
            .top(part(-12. + 34. * (1. - raised)))
            .w(part(50.))
            .h(part(72.))
            .opacity(raised.min(1.))
            .child(hand)
    });
    let strike = motion.mark("strike", who, seat.dead, SLASH);
    let ring = motion.mark("ring", who, seat.chosen, PEN);
    let name = div()
        .relative()
        .flex_none()
        .whitespace_nowrap()
        .text_size(u(size))
        .line_height(u(height))
        .text_color(rgb(color))
        .child(name)
        .children(strike.map(|drawn| {
            marks::strike(drawn)
                .absolute()
                .left(u(-4.))
                .right(u(-4.))
                .top(u((height * 0.45).round()))
                .h(u(12.))
        }))
        .children(ring.map(|drawn| {
            marks::ring(if seat.nominated { RED } else { GOLD }, drawn)
                .absolute()
                .left(u(-26.))
                .right(u(-26.))
                .top(u(-5.))
                .h(u(height + 10.))
        }));
    let team = match (seat.barred, seat.evil) {
        (true, _) => SPENT,
        (_, true) => theme::EVIL,
        _ => MUTED,
    };
    let alone = seat.character.is_none();
    let character = seat.character.map(|character| {
        small(layout)
            .opacity(enter("character", format!("{who} {character}")))
            .mt(u(6.))
            .flex()
            .items_center()
            .gap(u(6.))
            .text_color(rgb(team))
            .when(seat.evil, |row| {
                row.italic()
                    .child(marks::horns(team).w(u(17.)).h(u(12.)).flex_none())
            })
            .child(character)
    });
    let several = notes.len() > 1;
    let notes = notes.into_iter().map(|row| {
        div()
            .flex()
            .gap(u(GAP))
            .children(row.into_iter().map(|(text, color)| {
                let quiet = seat.quiet_note && color == MUTED;
                div()
                    .text_color(rgb(color))
                    .opacity(enter("note", format!("{who} {text}")))
                    .when(!quiet, |note| note.font_weight(FontWeight::MEDIUM))
                    .child(text)
            }))
    });
    let note = small(layout)
        // Clear of the ring, where no character comes between.
        .when(alone, |note| note.mt(u(6.)))
        .text_size(u(note_size))
        .when(several, |note| note.line_height(u(row_height)))
        .flex()
        .flex_col()
        .items_center()
        .when(seat.barred, |note| note.opacity(0.5))
        .children(notes);
    div()
        .w(u(200.))
        .flex()
        .flex_col()
        .items_center()
        .child(
            div()
                .relative()
                .flex_none()
                .size(u(icon))
                .children(picture)
                .children(hand),
        )
        .child(name)
        .children(character)
        .child(note)
}

/// Words of a colour each.
type Row = Vec<(String, u32)>;
type Naming = fn(&str) -> String;

/// What goes under a name, in rows, and its size. All of it is always there:
/// it takes more rows, then loses the names of characters, then gets smaller.
fn notes(seat: &Seat, layout: &Layout, window: &Window) -> (Vec<Row>, f32) {
    let color = match (seat.nominated, seat.quiet_note) {
        (true, _) => theme::WARNING,
        (_, true) => MUTED,
        _ => WHITE,
    };
    let room = layout.touch[0] + 16.;
    let rows = |named: Naming, size: f32| {
        let note = (!seat.note.is_empty()).then(|| (seat.note.clone(), color));
        let effects = seat.effects.iter();
        let effects = effects.map(|name| (named(name), theme::effect(name)));
        let (mut rows, mut left): (Vec<Row>, f32) = (Vec::new(), 0.);
        for part in note.into_iter().chain(effects) {
            let width = theme::label_width(&part.0, size, window);
            match rows.last_mut() {
                Some(row) if left >= GAP + width => {
                    row.push(part);
                    left -= GAP + width;
                }
                _ => {
                    rows.push(vec![part]);
                    left = room - width;
                }
            }
            if left < 0. {
                return None;
            }
        }
        Some(rows)
    };
    let full: Naming = if seat.whole { polish } else { brief };
    // What to call them, in how many rows at most, and how large.
    let ways: [(Naming, usize, f32); 8] = [
        (full, 1, 1.),
        (full, 1, 0.88),
        (full, 2, 1.),
        (full, 2, 0.88),
        (short, 2, 1.),
        (short, 3, 0.94),
        (short, 3, 0.8),
        (short, usize::MAX, 0.65),
    ];
    let mut found = ways.into_iter().filter_map(|(named, most, part)| {
        let size = layout.small * part;
        let rows = rows(named, size).filter(|rows| rows.len() <= most)?;
        Some((rows, size))
    });
    found.next().unwrap_or_default()
}

/// A name and its size. One too long to read when it is made to fit is cut.
fn shorten(name: &str, layout: &Layout, room: f32, window: &Window) -> (String, f32) {
    const LEAST: f32 = 15.;
    let size = fit(name, layout.name, room, window);
    if size >= LEAST {
        return (name.to_string(), size);
    }
    let mut cut = name.to_string();
    while cut.pop().is_some() {
        let shown = format!("{}…", cut.trim_end());
        if theme::width(&shown, LEAST, window) <= room {
            return (shown, LEAST);
        }
    }
    (name.to_string(), size)
}

fn small(layout: &Layout) -> Div {
    div()
        .font_family(theme::LABEL)
        .flex_none()
        .whitespace_nowrap()
        .text_size(u(layout.small))
        .line_height(u(layout.small_height))
}

/// The phase in the middle of the circle, and a line under it.
pub fn middle(layout: Layout, name: String, note: String) -> impl IntoElement {
    let size = layout.title;
    div()
        .absolute()
        .left(u(layout.centre[0] - 150.))
        .top(u(layout.centre[1] - 76. + (88. - size) / 2.))
        .w(u(300.))
        .flex()
        .flex_col()
        .items_center()
        .gap(u(14.))
        .child(theme::title(name, size))
        .child(line(note, 22., MUTED))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seat_1_is_at_the_bottom_and_seats_run_clockwise() {
        let layout = Layout::stage(12);
        let [x, y] = layout.seat(0, 12);
        assert!(x < layout.centre[0] && y > layout.centre[1] + 300.);
        // Clockwise from the bottom goes left, then up.
        assert!(layout.seat(2, 12)[0] < x);
        assert!(layout.seat(6, 12)[1] < layout.centre[1] - 300.);
    }

    #[test]
    fn a_place_is_the_same_by_its_angle() {
        let layout = Layout::stage(9);
        for at in [layout.seat(3, 9), [500., 200.]] {
            let [x, y] = layout.place(layout.round(at));
            assert!((x - at[0]).hypot(y - at[1]) < 0.01);
        }
    }

    #[test]
    fn touch_areas_never_overlap_and_stay_large() {
        for players in 5..=15 {
            for layout in [Layout::stage(players), Layout::beside_sheet(players)] {
                for a in 0..players {
                    let ([ax, ay], [aw, ah]) =
                        (layout.seat(a, players), layout.touch_area(a, players));
                    assert!(aw >= 48. && ah >= 48., "{players} players: {aw} x {ah}");
                    for b in 0..a {
                        let ([bx, by], [bw, bh]) =
                            (layout.seat(b, players), layout.touch_area(b, players));
                        let apart = (ax - bx).abs() >= (aw + bw) / 2. - 1.
                            || (ay - by).abs() >= (ah + bh) / 2. - 1.;
                        assert!(apart, "{players} players: seats {a} and {b} overlap");
                    }
                }
            }
        }
    }
}
