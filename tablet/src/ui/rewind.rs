//! "Fix a mistake": everything that happened, in columns, and going back to any
//! of it. By day the nights stay covered, as the town may see the screen.

use deaths_door::game_state::Phase;
use deaths_door::routes::game::GameStateBase;
use gpui::{
    Context, Div, ElementId, IntoElement, ScrollHandle, StatefulInteractiveElement, Window, div,
    img, prelude::*, rgb,
};

use super::icons::{Scale, Tone};
use super::marks::{self, Pointing};
use super::motion::ARRIVE;
use super::play::{Checkpoint, Game};
use super::story::{self, Change, Story};
use super::theme::{
    BRIGHT, GOLD, MUTED, SELECTED, TEXT, WARNING, WHITE, fit, fit_label, label, line, prose, title,
    u,
};
use super::{Act, App, turn};

/// How many days and nights fit beside each other.
const COLUMNS: usize = 4;
const NIGHT: u32 = 0x0b1122;
const DAY: u32 = 0x1c150b;

/// Everything a press can do here, besides the main button.
#[derive(Clone, Debug, PartialEq)]
pub enum Do {
    /// The last thing that was right. Again to change one's mind.
    Pick(usize),
    Cancel,
    /// Go back in a copy, and keep the game as it is.
    Copy,
    /// The first version, or the copy.
    Switch,
    UndoOne,
    PutBack,
    Earlier,
    Later,
    Close,
}

/// How the game was gone back in.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum How {
    Undo,
    Copy,
}

/// How everything was before going back, to return to.
#[derive(Clone)]
pub struct Before {
    pub how: How,
    pub game: uuid::Uuid,
    pub here: Checkpoint,
    pub past: Vec<Checkpoint>,
}

#[derive(Default)]
pub struct Rewind {
    pub picked: Option<usize>,
    /// The first column to show, when it isn't the last few.
    from: Option<usize>,
    /// What was just taken back, latest last.
    pub undone: Vec<Before>,
    /// The latest column, which shows its end.
    latest: ScrollHandle,
}

impl Rewind {
    pub fn show_latest(&self) {
        self.latest.scroll_to_bottom();
    }

    /// Whether `act` was only about what is shown.
    pub fn look(&mut self, act: &Do, columns: usize) -> bool {
        let last = columns.saturating_sub(COLUMNS);
        let from = self.from.unwrap_or(last).min(last);
        // One column stays, to keep one's place.
        self.from = match act {
            Do::Earlier => Some(from.saturating_sub(COLUMNS - 1)),
            Do::Later => Some(from + COLUMNS - 1).filter(|from| *from < last),
            _ => return false,
        };
        true
    }
}

impl App {
    pub(super) fn render_rewind(
        &mut self,
        game: &GameStateBase,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let play = self.game().expect("it is being shown");
        let Some(rewind) = &play.rewind else {
            return div();
        };
        let story = play.story.clone();
        let covered = play.covers_nights();
        let (picked, from, latest) = (rewind.picked, rewind.from, rewind.latest.clone());
        let undone = rewind.undone.last().map(|before| before.how);

        let parts = story.as_ref().map_or(0, |story| story.parts.len());
        let last = parts.saturating_sub(COLUMNS);
        let from = from.unwrap_or(last).min(last);
        let top = self.rewind_top(game, [from > 0, from < last], covered, window);
        let columns: Vec<_> = match &story {
            Some(story) => (from..parts.min(from + COLUMNS))
                .map(|part| self.render_part(game, story, part, picked, covered, &latest, cx))
                .collect(),
            None => Vec::new(),
        };
        // Earlier days and nights come from the left.
        let turn = self.motion.turn("columns", "", from as f32, ARRIVE);
        let columns = columns.into_iter().map(|column| {
            let column = div().flex_1().min_w_0().h_full().flex().child(column);
            column
                .relative()
                .left(u(60. * turn))
                .opacity(1. - turn.abs() * 0.8)
        });
        let unread = play_says(self.game().expect("it is being shown"));
        let bottom = match &story {
            Some(story) => self.rewind_bottom(game, story, picked, undone, covered, window, cx),
            None => {
                self.mean("reading".into(), cx);
                div().h(u(124.))
            }
        };
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(top)
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .pl(u(26.))
                    .pr(u(26.))
                    .pb(u(16.))
                    .flex()
                    .gap(u(10.))
                    .children(columns)
                    .children(unread.filter(|_| story.is_none())),
            )
            .child(bottom.flex_none())
    }

    fn rewind_top(
        &self,
        game: &GameStateBase,
        [earlier, later]: [bool; 2],
        covered: bool,
        window: &Window,
    ) -> Div {
        let play = self.game().expect("it is being shown");
        let day = play.story.as_ref().is_some_and(|story| story.by_day());
        let peek = if covered {
            "Show the nights for 10 seconds"
        } else {
            "Cover the nights"
        };
        let top = div()
            .flex_none()
            .h(u(72.))
            .pl(u(26.))
            .pr(u(32.))
            .flex()
            .items_center()
            .gap(u(10.))
            .child(title("Fix a mistake", 52.).mr(u(16.)))
            .children(day.then(|| {
                let color = if covered { TEXT } else { GOLD };
                let peek = self
                    .option(Act::Peek, !covered)
                    .child(label(peek, 19., color));
                peek.h(u(50.)).px(u(18.))
            }));
        // What went wrong needs their room.
        if let Some(failed) = self.render_failed() {
            return top.child(div().flex_1()).child(failed);
        }
        let act = |act: Do| Act::Rewind(act);
        let back = match (game.winner, game.phase) {
            (Some(_), _) => "Back to the end".to_string(),
            (_, Phase::Day) => "Back to the day".into(),
            _ => format!("Back to night {}", game.day_number + 1),
        };
        let copy = play.playing_copy(game.game_id).map(|copy| {
            let (playing, other) = if copy {
                ("Playing the copy", "Switch to the first version")
            } else {
                ("Playing the first version", "Switch to the copy")
            };
            div()
                .flex()
                .items_center()
                .gap(u(14.))
                .child(label(playing, fit_label(playing, 19., 230., window), MUTED))
                .child(self.small_button(act(Do::Switch), other))
        });
        top.children(earlier.then(|| self.small_button(act(Do::Earlier), "Earlier")))
            .children(later.then(|| self.small_button(act(Do::Later), "Later")))
            .child(div().flex_1())
            .children(copy)
            .child(
                self.button(act(Do::Close))
                    .h(u(50.))
                    .px(u(18.))
                    .child(label(back, 19., TEXT)),
            )
    }

    /// One day or night.
    #[allow(clippy::too_many_arguments)]
    fn render_part(
        &mut self,
        game: &GameStateBase,
        story: &Story,
        at: usize,
        picked: Option<usize>,
        covered: bool,
        latest: &ScrollHandle,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let part = &story.parts[at];
        let night = part.phase == Phase::Night;
        let last = story.things.len() - 1;
        let hidden = covered && night;
        let things = part.things.clone().filter(|_| !hidden);
        let things: Vec<_> = things
            .map(|i| {
                let on = picked == Some(i);
                let off = picked.is_some_and(|picked| i > picked);
                let secret = covered && story.text(i, true) != story.text(i, false);
                let character = story.things[i].character.as_ref().filter(|_| !secret);
                let icon = character.and_then(|name| turn::character(game, name));
                let icon = icon.and_then(|character| {
                    let evil = turn::is_evil_character(&character);
                    let tone = if evil { Tone::Evil } else { Tone::Bone };
                    self.icon(&character.icon_path, tone, Scale::Seat, cx)
                });
                let color = match (on, off) {
                    (true, _) => GOLD,
                    (_, true) => MUTED,
                    _ if secret => MUTED,
                    _ => 0xe3cbc8,
                };
                // A click rather than a press, as the column also scrolls.
                div()
                    .id(("thing", i))
                    .relative()
                    .flex_none()
                    .min_h(u(62.))
                    .py(u(6.))
                    .pl(u(16.))
                    .pr(u(10.))
                    .flex()
                    .items_center()
                    .gap(u(12.))
                    .when(on, |row| row.bg(rgb(SELECTED)))
                    .when(off, |row| row.opacity(0.45))
                    .active(|row| row.bg(rgb(SELECTED)))
                    .on_click(cx.listener(move |app, _, _, cx| {
                        app.act(Act::Rewind(Do::Pick(i)), cx);
                    }))
                    .children(icon.map(|image| {
                        let icon = img(image).absolute().left(u(-11.)).top(u(-11.));
                        let icon = icon.size(u(66.));
                        div().relative().flex_none().size(u(44.)).child(icon)
                    }))
                    .child(
                        // Each sentence on a line of its own.
                        prose(story.text(i, covered).replace(". ", ".\n"), 19., color)
                            .flex_1()
                            .min_w_0()
                            .line_height(u(25.))
                            .when(off, |text| text.line_through()),
                    )
            })
            .collect();
        let here = part.things.contains(&last) && picked.is_none();
        let here = here.then(|| {
            let up = Pointing {
                angle: -std::f32::consts::FRAC_PI_2,
                reach: 0.,
                size: 0.76,
            };
            div()
                .flex_none()
                .h(u(88.))
                .pl(u(16.))
                .flex()
                .items_center()
                .gap(u(14.))
                .child(
                    div()
                        .relative()
                        .flex_none()
                        .w(u(44.))
                        .h(u(76.))
                        .child(marks::hand([22., 1.], up).absolute().inset_0()),
                )
                .child(line("You are here", 24., WHITE))
        });
        let list = div()
            .id(ElementId::from(("part", at)))
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap(u(4.))
            .when(part.things.contains(&last), |list| {
                list.track_scroll(latest)
            })
            .children(things)
            .children(here);
        div()
            .flex_1()
            .min_w_0()
            .max_w(u(320.))
            .h_full()
            .pt(u(22.))
            .bg(rgb(if night { NIGHT } else { DAY }))
            .flex()
            .flex_col()
            .child(line(part.name(), 40., WHITE).pl(u(16.)).mb(u(8.)))
            .children(hidden.then(|| label("Covered by day", 19., MUTED).pl(u(16.)).mt(u(4.))))
            .child(list)
    }

    #[allow(clippy::too_many_arguments)]
    fn rewind_bottom(
        &mut self,
        game: &GameStateBase,
        story: &Story,
        picked: Option<usize>,
        undone: Option<How>,
        covered: bool,
        window: &Window,
        cx: &Context<Self>,
    ) -> Div {
        let last = story.things.len() - 1;
        let change = picked.and_then(|picked| story.going_back(picked, covered));
        self.mean(format!("rewind {picked:?} {undone:?} {last}"), cx);
        let place = match game.phase {
            Phase::Day => story::name(Phase::Day, game.day_number),
            night => story::name(night, game.day_number + 1),
        };
        let (say, detail) = match (&change, undone) {
            (Some(change), _) => (change.say.clone(), change.detail.clone()),
            (_, Some(How::Copy)) => (
                "You are now playing the copy".into(),
                format!("The first version is saved. {}", story.standing(covered)),
            ),
            (_, Some(How::Undo)) => (
                format!("Done. Back in {}", place.to_lowercase()),
                story.standing(covered),
            ),
            _ if last == 0 => (
                "This is the start of the game".into(),
                "There is nothing left to take back.".into(),
            ),
            _ => (
                "Tap the last thing that was right".into(),
                "You can check what changes before anything is taken back.".into(),
            ),
        };
        let act = |act: Do| Act::Rewind(act);
        let side = |act: Act, text: &'static str, note: &'static str, width: f32| {
            self.button(act)
                .flex_col()
                .w(u(width))
                .h(u(92.))
                .mr(u(12.))
                .child(line(text, 21., TEXT))
                .children((!note.is_empty()).then(|| label(note, 17., MUTED)))
        };
        let main = |text: &str, note: String, width: f32| {
            let size = fit(text, 30., width - 40., window);
            let room = fit_label(&note, 18., width - 40., window).max(15.);
            let button = self.main_button(Act::Main, text.to_string(), String::new(), true, size);
            let note = div()
                .max_w(u(width - 40.))
                .overflow_hidden()
                .child(label(note, room, WHITE).truncate());
            div().w(u(width)).flex().child(button.child(note))
        };
        let buttons = match (change, undone) {
            (Some(Change { count, .. }), _) => {
                let things = match count {
                    1 => "Takes back 1 thing".into(),
                    many => format!("Takes back {many} things"),
                };
                vec![
                    side(act(Do::Cancel), "Cancel", "", 112.),
                    side(act(Do::Copy), "Keep both", "Play on in a copy", 180.),
                    main("Go back to here", things, 304.),
                ]
            }
            (_, Some(_)) => {
                let alive = story.standing(covered);
                let alive = alive.split('.').next().unwrap_or_default();
                let more = (last > 0).then(|| side(act(Do::UndoOne), "Undo one more", "", 180.));
                let mut buttons: Vec<Div> = more.into_iter().collect();
                buttons.push(side(act(Do::PutBack), "Put it back", "", 150.));
                buttons.push(main("Carry on", format!("{place}, {alive}"), 304.));
                buttons
            }
            _ if last > 0 => vec![main("Undo the last thing", story.text(last, covered), 456.)],
            _ => Vec::new(),
        };
        div()
            .h(u(124.))
            .pl(u(26.))
            .flex()
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .pr(u(24.))
                    .child(line(say.clone(), fit(&say, 28., 640., window), WHITE))
                    .child(prose(detail, 20., MUTED).line_height(u(26.))),
            )
            .children(buttons)
    }
}

/// Instead of the columns, until the story is there.
fn play_says(game: &Game) -> Option<Div> {
    let (text, color) = match &game.unread {
        Some(why) => (format!("What happened can’t be read: {why}"), WARNING),
        None => ("Reading what happened.".to_string(), BRIGHT),
    };
    Some(div().pt(u(22.)).child(prose(text, 26., color)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn earlier_days_are_reached_and_left_again() {
        let mut rewind = Rewind::default();
        assert!(rewind.look(&Do::Earlier, 9));
        assert_eq!(rewind.from, Some(2));
        rewind.look(&Do::Earlier, 9);
        assert_eq!(rewind.from, Some(0));
        rewind.look(&Do::Later, 9);
        assert_eq!(rewind.from, Some(3));
        rewind.look(&Do::Later, 9);
        assert_eq!(rewind.from, None, "the end follows the game");
        assert!(!rewind.look(&Do::Cancel, 9));
    }
}
