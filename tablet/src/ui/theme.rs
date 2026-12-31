//! The look: the private half of the projector's page. Black ground, blood red,
//! an old book face. Red marks evil, death and what matters now; gold marks
//! what is chosen.

use std::borrow::Cow;

use gpui::{
    App, Div, FontFeatureTag, FontFeatures, FontWeight, Pixels, Point, Rems, SharedString, TextRun,
    Window, div, prelude::*, px, rems, rgb,
};

use super::tracking::widen;

/// The size the screens are drawn for. Other windows show the same, scaled.
pub const WIDTH: f32 = 1356.;
pub const HEIGHT: f32 = 960.;
/// The row at the top of most screens.
pub const TOP: f32 = 72.;
/// The left part, which holds the circle.
pub const STAGE: f32 = 900.;
/// The width of the text on the right.
pub const SIDE: f32 = 404.;

/// How round the corners of buttons and fields are.
pub const CORNER: f32 = 7.;

pub const GROUND: u32 = 0x000000;
pub const TEXT: u32 = 0xe9d2cf;
pub const BRIGHT: u32 = 0xf6e6e4;
pub const WHITE: u32 = 0xffffff;
pub const MUTED: u32 = 0xb39794;
pub const SPENT: u32 = 0x94716d;
pub const DEAD: u32 = 0xa8736f;
pub const WARNING: u32 = 0xff6a5c;
pub const RED: u32 = 0xe0231b;
/// Lines that only hold things together.
pub const FAINT: u32 = 0x4a1512;
pub const TITLE: u32 = 0xe62a20;
pub const EVIL: u32 = 0xff5a4a;
pub const GOLD: u32 = 0xf2b632;
pub const BUTTON: u32 = 0x29080a;
pub const BUTTON_PRESSED: u32 = 0x4a1013;
pub const BUTTON_OFF: u32 = 0x140405;
pub const SELECTED: u32 = 0x3a2c0c;
pub const MAIN: u32 = 0xa00d0a;
pub const SELECTED_PRESSED: u32 = 0x5e4713;
pub const MAIN_PRESSED: u32 = 0xc81712;
/// The main button before it takes presses.
pub const MAIN_WAITING: u32 = 0x5c0908;
pub const OUTLINE: u32 = 0x96504a;

// Colours for reminders, told apart at a glance on black. None is red or gold,
// which mean evil and chosen, or grey, which is lost among the labels.
const LIME: u32 = 0xd0ea4f;
const GREEN: u32 = 0x62d63f;
const MINT: u32 = 0xa4f5bd;
const TEAL: u32 = 0x25d3b0;
const CYAN: u32 = 0x27c4f2;
const ICE: u32 = 0xa6e1ff;
const BLUE: u32 = 0x5a9cff;
const INDIGO: u32 = 0x7f74ff;
const PURPLE: u32 = 0xb679ff;
const LILAC: u32 = 0xe2b3ff;
const MAGENTA: u32 = 0xf04ff0;
const PINK: u32 = 0xff8cc6;

/// A reminder's colour, which hints at what it does. Only those that mean the
/// same share one on a script, and those of one character, so that whoever the
/// Investigator could be told about is found by looking for a single colour.
pub fn effect(reminder: &str) -> u32 {
    match reminder {
        "Poisoned" => GREEN,
        _ if reminder.contains("Drunk") => PURPLE,
        "Safe" | "Has Ability" | "Ability Twice" | "Sober & Healthy" => TEAL,
        // Frozen: there is nothing more they can do.
        "No Ability" | "Once" | "Dead" => ICE,
        // As pale as a ghost.
        "Died Today" | "Haircuts Tonight" => MINT,
        _ if reminder.starts_with("Is the ") => MAGENTA,
        _ if reminder.starts_with("Washerwoman's ") => BLUE,
        _ if reminder.starts_with("Librarian's ") => CYAN,
        _ if reminder.starts_with("Investigator's ") => PURPLE,
        "Fortune Teller's Red Herring" | "Mad" | "3 Attacks" => PINK,
        // What counts when the town votes.
        "Butler's Master" | "Survives Execution" => LIME,
        "Minion Nominated" | "Minion Not Nominated" => CYAN,
        _ if reminder.contains("Vote") || reminder.contains("Nominate") => LIME,
        "Cannot die" => CYAN,
        "Alive" => INDIGO,
        "Cursed" | "Chosen" | "Chosen Last Night" | "Ravenkeeper's Target" => LILAC,
        // Counted up for whoever asks at night.
        "Abnormal" | "Correct" => INDIGO,
        _ => BLUE,
    }
}

/// Names and sentences.
const BOOK: &str = "Spectral";
/// Whatever is small: the thin strokes of the others break up.
pub const LABEL: &str = "Source Sans 3";
const TITLE_FACE: &str = "IM FELL Double Pica";

/// `part` of the way from one colour to another.
pub fn mix(from: u32, to: u32, part: f32) -> u32 {
    let channel = |shift: u32| {
        let [from, to] = [from, to].map(|color| (color >> shift & 0xff) as f32);
        ((from + (to - from) * part).round() as u32) << shift
    };
    channel(16) | channel(8) | channel(0)
}

/// A length on the 1356 x 960 screen. It is in rems, and the window sets the
/// rem to fit, so everything scales together.
pub fn u(length: f32) -> Rems {
    rems(length / 16.)
}

/// Lay cells out in rows of `columns`. A row that wraps by itself drops its
/// last cell when its widths, rounded to the display's pixels, no longer fit.
pub fn in_rows(columns: usize, cells: Vec<Div>) -> Vec<Div> {
    let mut cells = cells.into_iter().peekable();
    let mut rows = Vec::new();
    while cells.peek().is_some() {
        let row = cells.by_ref().take(columns.max(1));
        rows.push(div().flex().children(row));
    }
    rows
}

/// Fit the screen to the window.
pub fn scale(window: &mut Window) {
    let size = window.viewport_size();
    let scale = (f32::from(size.width) / WIDTH).min(f32::from(size.height) / HEIGHT);
    window.set_rem_size(px(16. * scale));
}

/// How far the screen is from the window's corner, in design units.
pub fn corner(window: &Window) -> [f32; 2] {
    let unit = f32::from(window.rem_size()) / 16.;
    let size = window.viewport_size();
    let spare = |size: Pixels, screen: f32| ((f32::from(size) / unit - screen) / 2.).max(0.);
    [spare(size.width, WIDTH), spare(size.height, HEIGHT)]
}

/// A place in the window, in design units on the screen.
pub fn on_screen(at: Point<Pixels>, window: &Window) -> [f32; 2] {
    let unit = f32::from(window.rem_size()) / 16.;
    let [left, top] = corner(window);
    [f32::from(at.x) / unit - left, f32::from(at.y) / unit - top]
}

pub fn load_fonts(cx: &App) {
    let book: [&'static [u8]; 4] = [
        include_bytes!("../../assets/fonts/Spectral-Regular.ttf"),
        include_bytes!("../../assets/fonts/Spectral-Italic.ttf"),
        include_bytes!("../../assets/fonts/Spectral-Medium.ttf"),
        include_bytes!("../../assets/fonts/IMFellDoublePica-Regular.ttf"),
    ];
    let label: [&'static [u8]; 3] = [
        include_bytes!("../../assets/fonts/SourceSans3-Regular.ttf"),
        include_bytes!("../../assets/fonts/SourceSans3-It.ttf"),
        include_bytes!("../../assets/fonts/SourceSans3-Medium.ttf"),
    ];
    // Small light letters on black run together at their usual spacing.
    let label = label.map(|font| widen(font, 0.025).map_or(Cow::Borrowed(font), Cow::Owned));
    let fonts = book.map(Cow::Borrowed).into_iter().chain(label).collect();
    if let Err(error) = cx.text_system().add_fonts(fonts) {
        eprintln!("deaths-door: can't load the fonts: {error}");
    }
}

/// Lining figures, all of one width, so counts and the clock don't shift.
fn figures() -> FontFeatures {
    let on = |tag: [u8; 4]| FontFeatureTag::new(tag).map(|tag| (tag, 1));
    FontFeatures::new([on(*b"lnum"), on(*b"tnum")].into_iter().flatten())
}

/// Body text on the ground.
pub fn page() -> Div {
    div()
        .bg(rgb(GROUND))
        .text_color(rgb(TEXT))
        .font_family(BOOK)
        .font_weight(FontWeight::NORMAL)
        .font_features(figures())
        .text_size(u(18.))
        .line_height(u(24.))
}

/// One line of text of a size.
pub fn line(text: impl Into<SharedString>, size: f32, color: u32) -> Div {
    div()
        .flex_none()
        .whitespace_nowrap()
        .text_size(u(size))
        .line_height(u((size * 1.3).round()))
        .text_color(rgb(color))
        .child(text.into())
}

/// One line of small text: a note, a character under a name, a small button.
pub fn label(text: impl Into<SharedString>, size: f32, color: u32) -> Div {
    line(text, size, color).font_family(LABEL)
}

/// Text that wraps.
pub fn prose(text: impl Into<SharedString>, size: f32, color: u32) -> Div {
    div()
        .text_size(u(size))
        .line_height(u((size * 1.35).round()))
        .text_color(rgb(color))
        .child(text.into())
}

/// Text that wraps in `room`, with lines of about the same length, so no word
/// is left alone on the last.
pub fn balanced(
    text: impl Into<SharedString>,
    size: f32,
    color: u32,
    room: f32,
    window: &Window,
) -> Div {
    let text = text.into();
    let space = width(" ", size, window);
    let words: Vec<f32> = text
        .split_whitespace()
        .map(|word| width(word, size, window))
        .collect();
    let lines = |room: f32| {
        let (mut lines, mut at) = (1, 0.);
        for word in &words {
            if at > 0. && at + space + word > room {
                lines += 1;
                at = 0.;
            }
            at += word + if at > 0. { space } else { 0. };
        }
        lines
    };
    let least = words.iter().copied().fold(0., f32::max);
    let (mut narrow, mut wide) = (least.min(room), room);
    let fewest = lines(room);
    while wide - narrow > 4. {
        let middle = (narrow + wide) / 2.;
        if lines(middle) > fewest {
            narrow = middle;
        } else {
            wide = middle;
        }
    }
    // Some over, as text wraps by the width of its letters without kerning,
    // which is more than that of its words.
    prose(text, size, color).w(u((wide * 1.05 + 4.).min(room)))
}

/// The phase or the screen's name, in the title face. One to a screen.
pub fn title(text: impl Into<SharedString>, size: f32) -> Div {
    div()
        .flex_none()
        .whitespace_nowrap()
        .font_family(TITLE_FACE)
        .font_weight(FontWeight::NORMAL)
        .font_features(FontFeatures::default())
        .text_size(u(size))
        .line_height(u((size * 1.18).round()))
        .text_color(rgb(TITLE))
        .child(text.into())
}

/// How wide a `line` of `text` is, in design units.
pub fn width(text: &str, size: f32, window: &Window) -> f32 {
    measure(text, size, BOOK, window)
}

/// The same for a `label`.
pub fn label_width(text: &str, size: f32, window: &Window) -> f32 {
    measure(text, size, LABEL, window)
}

fn measure(text: &str, size: f32, face: &'static str, window: &Window) -> f32 {
    let mut font = gpui::font(face);
    font.features = figures();
    let run = TextRun {
        len: text.len(),
        font,
        color: Default::default(),
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    let text: SharedString = text.replace('\n', " ").into();
    let line = window
        .text_system()
        .shape_line(text, px(size), &[run], None);
    f32::from(line.width())
}

/// The largest size, up to `max`, at which a `line` is no wider than `room`.
pub fn fit(text: &str, max: f32, room: f32, window: &Window) -> f32 {
    shrink(max, room, width(text, max, window))
}

/// The same for a `label`.
pub fn fit_label(text: &str, max: f32, room: f32, window: &Window) -> f32 {
    shrink(max, room, measure(text, max, LABEL, window))
}

fn shrink(max: f32, room: f32, width: f32) -> f32 {
    // A little under, as sizes are rounded to the pixel when drawn.
    let part = room * 0.985 / width.max(1.);
    if part >= 1. {
        max
    } else {
        (max * part).floor()
    }
}

/// Colours from the top and the bottom of lit text.
type Light = [[f32; 3]; 2];
const BLOOD: Light = [[255., 64., 52.], [230., 42., 32.]];
const SKY: Light = [[165., 208., 255.], [91., 155., 234.]];

/// Text lit from above, as wide as it needs.
fn lit(text: SharedString, size: f32, face: &'static str, [top, bottom]: Light) -> Div {
    const BANDS: usize = 8;
    let height = size * 1.05;
    let band = height / BANDS as f32;
    let words = move || {
        div()
            .whitespace_nowrap()
            .font_family(face)
            .text_size(u(size))
            .line_height(u(height))
            .child(text.clone())
    };
    // Text has one colour, so the gradient is the same line in thin bands.
    let bands = (0..BANDS).map(|i| {
        let at = (((i as f32 + 0.5) / BANDS as f32 - 0.2) / 0.65).clamp(0., 1.);
        let mix = |c: usize| (top[c] + (bottom[c] - top[c]) * at).round() as u32;
        let above = i as f32 * band;
        // The last holds the tails of letters. The others overlap a little, or
        // rounding to whole pixels leaves a dark line between two of them.
        let tail = if i == BANDS - 1 { size * 0.2 } else { 1. };
        div()
            .absolute()
            .left_0()
            .right(u(-4.))
            .top(u(above))
            .h(u(band + tail))
            .overflow_hidden()
            .child(
                words()
                    .absolute()
                    .left_0()
                    .top(u(-above))
                    .text_color(rgb(mix(0) << 16 | mix(1) << 8 | mix(2))),
            )
    });
    div()
        .relative()
        .flex_none()
        // Only there for its width.
        .child(words().invisible())
        .children(bands)
}

/// Red text lit from above: a name in the middle of things, or the clock.
pub fn blood(text: impl Into<SharedString>, size: f32) -> Div {
    lit(text.into(), size, BOOK, BLOOD)
}

/// Who won, across the screen.
pub fn victory(text: impl Into<SharedString>, size: f32, evil: bool) -> Div {
    let light = if evil { BLOOD } else { SKY };
    lit(text.into(), size, TITLE_FACE, light).font_weight(FontWeight::NORMAL)
}

/// The name of whoever matters now, at the top of the right side.
pub fn headline(text: impl Into<SharedString>, size: f32) -> Div {
    let name = div().flex_none().h(u(96.)).flex().items_end();
    name.child(blood(text, size))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Reminders that mean the same, whoever they are from.
    fn meaning(reminder: &str) -> &str {
        match reminder {
            "No Ability" | "Once" | "Dead" => "No Ability",
            "Abnormal" | "Correct" => "Counted",
            "Chosen Last Night" => "Chosen",
            _ if reminder.contains("Drunk") => "Drunk",
            _ if reminder.starts_with("Is the ") => "Is the",
            _ => reminder,
        }
    }

    #[test]
    fn only_a_characters_own_reminders_look_the_same() {
        use deaths_door::script_name::ScriptName;
        for script in ScriptName::ALL {
            let cast = super::super::plan::cast(script);
            let all = cast
                .iter()
                .flat_map(|c| c.status_effects.iter().map(|name| (&c.name, name)));
            let all: Vec<_> = all.collect();
            assert!(!all.is_empty());
            for (owner, a) in &all {
                for (other, b) in &all {
                    let related = owner == other || meaning(a) == meaning(b);
                    assert!(related || effect(a) != effect(b), "{a} and {b}");
                }
            }
        }
    }

    #[test]
    fn right_and_wrong_look_the_same() {
        for (right, wrong) in [
            ("Washerwoman's Townsfolk", "Washerwoman's Wrong"),
            ("Librarian's Outsider", "Librarian's Wrong"),
            ("Investigator's Minion", "Investigator's Wrong"),
            ("Demon Voted", "Demon Not Voted"),
            ("Minion Nominated", "Minion Not Nominated"),
        ] {
            assert_eq!(effect(right), effect(wrong), "{right}");
        }
    }
}
