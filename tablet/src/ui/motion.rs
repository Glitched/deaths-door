//! How things move. The screens are drawn from scratch each time, so what is
//! on its way somewhere is remembered here, by name.
//!
//! - What a finger does shows at once. Only what follows from it takes time,
//!   and nothing waits for it.
//! - Marks are drawn, as with a pen, and fade when taken back.
//! - What moves by itself is on a spring, so it can be sent elsewhere halfway
//!   without a jolt.
//! - Secrets never fade out: `forget` drops every movement at once.
//! - Whatever goes round the table is moved by its angle, not straight across.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::f32::consts::TAU;
use std::rc::Rc;
use std::time::Instant;

use gpui::{Div, SpringConfig, SpringState, prelude::*};

use super::theme::u;

/// From 0 to 1 along a cubic Bézier curve, as in CSS, for so many seconds.
#[derive(Clone, Copy, Debug)]
pub struct Ease {
    curve: [f32; 4],
    seconds: f32,
}

const fn ease(curve: [f32; 4], seconds: f32) -> Ease {
    Ease { curve, seconds }
}

/// Something arrives because of a press. The finger already gave it its speed,
/// so it starts fast, and most of the time goes to coming to rest.
pub const ARRIVE: Ease = ease([0.12, 0.78, 0.2, 1.], 0.26);
/// Light coming up on black. Eyes are quick to see the first of it, so it is
/// nearly even: any faster at the start and it would look like a jump.
pub const LIGHT: Ease = ease([0.3, 0.4, 0.6, 1.], 0.16);
/// A new day or night, for the whole room.
pub const DAWN: Ease = ease([0.22, 0.3, 0.4, 1.], 0.46);
/// A pen going round a name: off quickly, fastest across the top, and slowing
/// as it closes.
pub const PEN: Ease = ease([0.4, 0.25, 0.3, 1.], 0.3);
/// A blade through a name. It is still at full speed when it leaves.
pub const SLASH: Ease = ease([0.5, 0.1, 0.8, 0.75], 0.17);
/// Going away, which nobody needs to watch.
pub const LEAVE: Ease = ease([0.4, 0., 0.9, 0.7], 0.1);
/// The main button, dark until just before it takes presses again.
pub const KINDLE: Ease = ease(
    [0.6, 0., 0.7, 0.5],
    super::SETTLE.as_millis() as f32 / 1000.,
);
/// A button cooling after a press.
pub const COOL: Ease = ease([0.2, 0.5, 0.5, 1.], 0.22);

impl Ease {
    pub const fn lasting(self, seconds: f32) -> Self {
        Self { seconds, ..self }
    }

    /// How far it is after so many seconds.
    pub fn after(&self, seconds: f32) -> f32 {
        let time = seconds / self.seconds;
        if time <= 0. {
            return 0.;
        }
        if time >= 1. {
            return 1.;
        }
        let [x1, y1, x2, y2] = self.curve;
        let along = |a: f32, b: f32, t: f32| {
            let s = 1. - t;
            3. * s * s * t * a + 3. * s * t * t * b + t * t * t
        };
        // Time only goes forwards along the curve, so halving finds the place.
        let (mut low, mut high) = (0., 1.);
        for _ in 0..16 {
            let middle = (low + high) / 2.;
            if along(x1, x2, middle) < time {
                low = middle;
            } else {
                high = middle;
            }
        }
        along(y1, y2, (low + high) / 2.)
    }
}

/// A spring, by how it feels rather than by its physics.
#[derive(Clone, Copy, Debug)]
pub struct Spring {
    /// About how many seconds it takes.
    response: f32,
    /// At 1 it stops where it should. Below, it goes a little past.
    damping: f32,
    /// Closer than this is there.
    grain: f32,
}

/// The pointing hand has some weight, and swings a little past.
pub const HAND: Spring = Spring {
    response: 0.36,
    damping: 0.8,
    grain: 0.002,
};
/// Someone moving to another seat.
pub const SEAT: Spring = Spring {
    response: 0.34,
    damping: 0.86,
    grain: 0.0005,
};
/// The whole circle making room. So much moves that none of it may wobble.
pub const ROOM: Spring = Spring {
    response: 0.34,
    damping: 1.,
    grain: 0.002,
};
/// A hand shooting up.
pub const RAISE: Spring = Spring {
    response: 0.26,
    damping: 0.68,
    grain: 0.005,
};
/// A line growing with a count.
pub const COUNT: Spring = Spring {
    response: 0.4,
    damping: 0.9,
    grain: 0.0015,
};

impl Spring {
    pub const fn to_within(self, grain: f32) -> Self {
        Self { grain, ..self }
    }

    fn config(&self) -> SpringConfig {
        let turns = TAU / self.response;
        SpringConfig::new(turns * turns, 2. * self.damping * turns, 1.)
    }
}

/// A mark somewhere between not there and whole.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Drawn {
    /// How much of its line there is.
    pub part: f32,
    /// How dark it is.
    pub ink: f32,
}

impl Drawn {
    pub const WHOLE: Self = Self { part: 1., ink: 1. };

    pub fn part(part: f32) -> Self {
        Self { part, ink: 1. }
    }
}

/// Which kind of thing, and which one.
type Name = (&'static str, String);

enum Track {
    /// It is on the screen, and that is all.
    There,
    Timed {
        from: f32,
        to: f32,
        since: Instant,
    },
    Sprung {
        state: SpringState,
        to: f32,
        at: Instant,
    },
}

struct Moving {
    track: Track,
    /// The frame it was last drawn in.
    seen: u64,
}

struct Clock {
    now: Instant,
    frame: u64,
    /// The person using it asked for no movement.
    still: bool,
}

#[derive(Clone)]
pub struct Motion {
    tracks: Rc<RefCell<HashMap<Name, Moving>>>,
    clock: Rc<RefCell<Clock>>,
    moving: Rc<Cell<bool>>,
}

impl Motion {
    pub fn new(now: Instant) -> Self {
        Self {
            tracks: Rc::default(),
            clock: Rc::new(RefCell::new(Clock {
                now,
                frame: 0,
                still: false,
            })),
            moving: Rc::default(),
        }
    }

    /// Before anything is drawn.
    pub fn begin(&self, now: Instant, still: bool) {
        let mut clock = self.clock.borrow_mut();
        clock.now = now;
        clock.frame += 1;
        clock.still = still;
        self.moving.set(false);
    }

    /// After everything is: forgets what is no longer on the screen, and says
    /// whether the rest is still on its way.
    pub fn end(&self) -> bool {
        let frame = self.clock.borrow().frame;
        self.tracks
            .borrow_mut()
            .retain(|_, moving| moving.seen == frame);
        self.moving.get()
    }

    /// Nothing that was on the screen is on its way out any more.
    pub fn forget(&self) {
        self.tracks.borrow_mut().clear();
    }

    /// For the rest of this frame, everything is where it should be.
    pub fn skip(&self) {
        self.clock.borrow_mut().still = true;
    }

    pub fn is_moving(&self) -> bool {
        self.moving.get()
    }

    /// There is something else that needs another frame.
    pub fn stir(&self) {
        self.moving.set(true);
    }

    /// How far something is that began at `since`.
    pub fn past(&self, since: Instant, ease: Ease) -> f32 {
        let clock = self.clock.borrow();
        let part = ease.after(clock.now.duration_since(since).as_secs_f32());
        if clock.still || part >= 1. {
            return 1.;
        }
        self.stir();
        part
    }

    /// `then` gets the track, if there is one, and gives it back changed.
    fn track<T>(
        &self,
        name: Name,
        then: impl FnOnce(Option<Track>, Instant, bool) -> (Track, T),
    ) -> T {
        let clock = self.clock.borrow();
        let mut tracks = self.tracks.borrow_mut();
        let old = tracks.remove(&name).map(|moving| moving.track);
        let (track, result) = then(old, clock.now, clock.still);
        let seen = clock.frame;
        tracks.insert(name, Moving { track, seen });
        result
    }

    /// Whether this wasn't on the screen a moment ago.
    pub fn is_new(&self, kind: &'static str, name: impl Into<String>) -> bool {
        self.track((kind, name.into()), |old, _, _| {
            (Track::There, old.is_none())
        })
    }

    /// From wherever it is to `to`. What is new starts at `first`.
    fn timed(&self, name: Name, first: f32, to: f32, ease: Ease, wait: f32) -> f32 {
        self.track(name, |old, now, still| {
            let past = |since: Instant| now.duration_since(since).as_secs_f32() - wait;
            let here = |from: f32, to: f32, since| from + (to - from) * ease.after(past(since));
            let (from, since) = match old {
                Some(Track::Timed { from, to: t, since }) if t == to => (from, since),
                Some(Track::Timed { from, to, since }) => (here(from, to, since), now),
                _ => (first, now),
            };
            if still || from == to || past(since) >= ease.seconds {
                let from = to;
                return (Track::Timed { from, to, since }, to);
            }
            self.stir();
            (Track::Timed { from, to, since }, here(from, to, since))
        })
    }

    /// From 0 to 1, since it came on the screen.
    pub fn enter(&self, kind: &'static str, name: impl Into<String>, ease: Ease) -> f32 {
        self.timed((kind, name.into()), 0., 1., ease, 0.)
    }

    /// The same, unless it came along with something else that is `new`.
    pub fn enter_unless(
        &self,
        new: bool,
        kind: &'static str,
        name: impl Into<String>,
        ease: Ease,
    ) -> f32 {
        self.timed((kind, name.into()), f32::from(u8::from(new)), 1., ease, 0.)
    }

    /// The same, some seconds later.
    pub fn enter_after(
        &self,
        wait: f32,
        kind: &'static str,
        name: impl Into<String>,
        ease: Ease,
    ) -> f32 {
        self.timed((kind, name.into()), 0., 1., ease, wait)
    }

    /// Between 0 for off and 1 for on. What is new is as it should be.
    pub fn fade(&self, kind: &'static str, name: impl Into<String>, on: bool, ease: Ease) -> f32 {
        self.fade_after(0., kind, name, on, ease)
    }

    /// The same, but it is put on some seconds later.
    pub fn fade_after(
        &self,
        wait: f32,
        kind: &'static str,
        name: impl Into<String>,
        on: bool,
        ease: Ease,
    ) -> f32 {
        let (to, ease, wait) = match on {
            true => (1., ease, wait),
            false => (0., LEAVE, 0.),
        };
        self.timed((kind, name.into()), to, to, ease, wait)
    }

    /// A mark that is drawn when it is put on, and fades when it is taken off.
    pub fn mark(
        &self,
        kind: &'static str,
        name: impl Into<String>,
        on: bool,
        ease: Ease,
    ) -> Option<Drawn> {
        let at = self.fade(kind, name, on, ease);
        match on {
            true => Some(Drawn::part(at)),
            false => (at > 0.).then_some(Drawn { part: 1., ink: at }),
        }
    }

    /// A line on its way to a length, as pens go.
    pub fn draw(&self, kind: &'static str, name: impl Into<String>, to: f32) -> f32 {
        self.timed((kind, name.into()), to, to, PEN, 0.)
    }

    /// A number that rolls in from below when it went up, or from above.
    pub fn count(&self, name: &str, number: f32, what: Div) -> Div {
        let turn = self.turn("count", name, number, ARRIVE.lasting(0.2));
        match turn == 0. {
            true => what,
            false => what.relative().top(u(18. * turn)).opacity(1. - turn.abs()),
        }
    }

    /// How far from its place something new is that took the place of what was
    /// there: from 1, or -1 when `value` went down, to 0.
    pub fn turn(&self, kind: &'static str, name: impl Into<String>, value: f32, ease: Ease) -> f32 {
        self.track((kind, name.into()), |old, now, still| {
            // It goes from the value before to this one.
            let (from, since) = match old {
                Some(Track::Timed { from, to, since }) if to == value => (from, since),
                Some(Track::Timed { to, .. }) => (to, now),
                _ => (value, now),
            };
            let track = Track::Timed {
                from,
                to: value,
                since,
            };
            let past = now.duration_since(since).as_secs_f32();
            if still || from == value || past >= ease.seconds {
                return (track, 0.);
            }
            self.stir();
            (track, (value - from).signum() * (1. - ease.after(past)))
        })
    }

    /// On its way to `to`. What is new is there.
    pub fn follow(
        &self,
        kind: &'static str,
        name: impl Into<String>,
        to: f32,
        spring: Spring,
    ) -> f32 {
        self.follow_from(kind, name, to, to, spring)
    }

    /// The same, but what is new starts at `first`.
    pub fn follow_from(
        &self,
        kind: &'static str,
        name: impl Into<String>,
        first: f32,
        to: f32,
        spring: Spring,
    ) -> f32 {
        self.track((kind, name.into()), |old, now, still| {
            let config = spring.config();
            let mut state = match old {
                Some(Track::Sprung { state, to, at }) => {
                    config.step(state, to, now.duration_since(at).as_secs_f32())
                }
                _ => SpringState {
                    position: first,
                    velocity: 0.,
                },
            };
            if still || config.is_settled(state, to, spring.grain) {
                state = SpringState {
                    position: to,
                    velocity: 0.,
                };
            } else {
                self.stir();
            }
            let position = state.position;
            (Track::Sprung { state, to, at: now }, position)
        })
    }

    /// Where the only one of its kind on a spring was when it was last drawn.
    pub fn last(&self, kind: &'static str) -> Option<f32> {
        Some(self.latest(kind)?.0)
    }

    /// The same, and in which frame that was.
    fn latest(&self, kind: &'static str) -> Option<(f32, u64)> {
        let tracks = self.tracks.borrow();
        let moving = tracks.get(&(kind, String::new()))?;
        match moving.track {
            Track::Sprung { state, .. } => Some((state.position, moving.seen)),
            _ => None,
        }
    }

    /// Where it is now, if it is on this screen.
    pub fn at(&self, kind: &'static str) -> Option<f32> {
        let (at, seen) = self.latest(kind)?;
        (seen == self.clock.borrow().frame).then_some(at)
    }

    /// The same angle, but the one that is the shortest way round from where it
    /// was last.
    fn nearest(&self, kind: &'static str, name: &str, angle: f32) -> f32 {
        let tracks = self.tracks.borrow();
        let last = tracks.get(&(kind, name.to_string())).map(|m| &m.track);
        let Some(Track::Sprung { state, .. }) = last else {
            return angle;
        };
        let here = state.position;
        here + (angle - here + TAU / 2.).rem_euclid(TAU) - TAU / 2.
    }

    /// Towards an angle, the short way round.
    pub fn follow_angle(&self, kind: &'static str, name: &str, to: f32, spring: Spring) -> f32 {
        self.follow(kind, name, self.nearest(kind, name, to), spring)
    }

    /// The same as `hold`, for an angle.
    pub fn hold_angle(&self, kind: &'static str, name: &str, at: f32) {
        self.hold(kind, name, self.nearest(kind, name, at));
    }

    /// Under a finger, and so exactly there. Let go, it keeps the speed it had,
    /// up to a point: near the middle of the table a small move is a large turn.
    pub fn hold(&self, kind: &'static str, name: impl Into<String>, at: f32) {
        const MOST: f32 = 8.;
        self.track((kind, name.into()), |old, now, _| {
            let velocity = match old {
                Some(Track::Sprung {
                    state, at: then, ..
                }) => {
                    let past = now.duration_since(then).as_secs_f32();
                    let speed = (at - state.position) / past.max(0.001);
                    // Fingers shake, so not only the last movement counts.
                    let part = (past / 0.05).min(1.);
                    (state.velocity + (speed - state.velocity) * part).clamp(-MOST, MOST)
                }
                _ => 0.,
            };
            let state = SpringState {
                position: at,
                velocity,
            };
            let to = at;
            (Track::Sprung { state, to, at: now }, ())
        });
    }
}

/// `part` of the way in from `by`, across and down. It is all there to read
/// well before it has come to rest.
pub fn arriving(what: Div, part: f32, by: [f32; 2]) -> Div {
    if part >= 1. {
        return what;
    }
    let left = 1. - part;
    what.relative()
        .left(u(by[0] * left))
        .top(u(by[1] * left))
        .opacity((part * 1.25).min(1.))
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    /// Draws a frame every 8 ms for a while, and says what each one showed.
    fn frames(motion: &Motion, start: Instant, count: u64, draw: impl Fn() -> f32) -> Vec<f32> {
        let frame = |i| {
            motion.begin(start + Duration::from_millis(8 * i), false);
            let shown = draw();
            motion.end();
            shown
        };
        (0..count).map(frame).collect()
    }

    fn all() -> [Ease; 8] {
        [ARRIVE, LIGHT, DAWN, PEN, SLASH, LEAVE, KINDLE, COOL]
    }

    #[test]
    fn curves_go_from_0_to_1_and_never_back() {
        for ease in all() {
            assert_eq!((ease.after(0.), ease.after(ease.seconds)), (0., 1.));
            let at = |i: u8| ease.after(ease.seconds * f32::from(i) / 100.);
            assert!((1..=100).all(|i| at(i) >= at(i - 1)), "{ease:?}");
        }
    }

    #[test]
    fn what_a_press_brings_is_mostly_there_by_the_third_frame() {
        assert!(ARRIVE.after(0.05) > 0.5, "{}", ARRIVE.after(0.05));
    }

    #[test]
    fn a_blade_leaves_faster_than_a_pen() {
        let last = |ease: Ease| 1. - ease.after(ease.seconds * 0.9);
        assert!(last(SLASH) > 5. * last(PEN));
    }

    #[test]
    fn what_was_already_so_does_not_move() {
        let motion = Motion::new(Instant::now());
        let shown = frames(&motion, Instant::now(), 3, || {
            motion.fade("ring", "Ann", true, PEN)
        });
        assert_eq!(shown, [1., 1., 1.]);
        assert!(!motion.is_moving());
    }

    #[test]
    fn a_mark_is_drawn_and_then_fades() {
        let motion = Motion::new(Instant::now());
        let start = Instant::now();
        let at = |ms, on| {
            motion.begin(start + Duration::from_millis(ms), false);
            let drawn = motion.mark("ring", "Ann", on, PEN);
            motion.end();
            drawn
        };
        assert_eq!(at(0, false), None);
        assert_eq!(at(10, true).unwrap().part, 0.);
        let half = at(150, true).unwrap();
        assert!(half.part > 0.2 && half.part < 1. && half.ink == 1.);
        assert_eq!(at(400, true), Some(Drawn::WHOLE));
        at(410, false);
        let going = at(460, false).unwrap();
        assert!(going.part == 1. && going.ink > 0. && going.ink < 1.);
        assert_eq!(at(600, false), None);
    }

    #[test]
    fn a_new_place_halfway_makes_no_jolt() {
        let motion = Motion::new(Instant::now());
        let to = Cell::new(0.);
        let step = Cell::new(0);
        let shown = frames(&motion, Instant::now(), 150, || {
            step.set(step.get() + 1);
            match step.get() {
                5 => to.set(1.),
                20 => to.set(-0.5),
                _ => {}
            }
            motion.follow("seat", "Ann", to.get(), SEAT)
        });
        assert_eq!(shown.last(), Some(&-0.5));
        let speeds: Vec<f32> = shown.windows(2).map(|w| w[1] - w[0]).collect();
        // The speed changes little from any frame to the next.
        assert!(speeds.windows(2).all(|w| (w[1] - w[0]).abs() < 0.06));
        assert!(!motion.is_moving());
    }

    #[test]
    fn the_hand_turns_the_short_way() {
        let motion = Motion::new(Instant::now());
        let to = Cell::new(3.);
        let shown = frames(&motion, Instant::now(), 100, || {
            let shown = motion.follow_angle("hand", "", to.get(), HAND);
            to.set(-3.);
            shown
        });
        let end = shown.last().unwrap();
        assert!((end - (TAU - 3.)).abs() < 0.01, "{end}");
        assert!(shown.iter().all(|at| *at > 2.9 && *at < 3.4));
    }

    #[test]
    fn counts_come_from_the_side_they_went_to() {
        let motion = Motion::new(Instant::now());
        let start = Instant::now();
        let at = |ms, value| {
            motion.begin(start + Duration::from_millis(ms), false);
            let shown = motion.turn("votes", "", value, ARRIVE);
            motion.end();
            shown
        };
        assert_eq!(at(0, 3.), 0.);
        assert_eq!(at(10, 4.), 1.);
        assert_eq!(at(400, 4.), 0.);
        assert_eq!(at(410, 2.), -1.);
    }

    #[test]
    fn let_go_it_keeps_its_speed() {
        let motion = Motion::new(Instant::now());
        let start = Instant::now();
        for i in 0..20 {
            motion.begin(start + Duration::from_millis(8 * i), false);
            motion.hold("seat", "Ann", i as f32 * 0.04);
            motion.end();
        }
        motion.begin(start + Duration::from_millis(8 * 20), false);
        // Its seat is behind it, but it was going the other way.
        let next = motion.follow("seat", "Ann", 0., SEAT);
        assert!(next > 0.76, "{next}");
    }

    #[test]
    fn nothing_moves_for_who_asked_for_that() {
        let motion = Motion::new(Instant::now());
        motion.begin(Instant::now(), true);
        assert_eq!(motion.enter("side", "", ARRIVE), 1.);
        assert_eq!(motion.follow_from("aside", "", 0., 1., ROOM), 1.);
        assert!(!motion.end());
    }

    #[test]
    fn forgotten_is_gone_at_once() {
        let motion = Motion::new(Instant::now());
        motion.begin(Instant::now(), false);
        motion.fade("lamp", "Ann", true, LIGHT);
        motion.end();
        motion.forget();
        motion.begin(Instant::now(), false);
        assert_eq!(motion.fade("lamp", "Ann", false, LIGHT), 0.);
    }
}
