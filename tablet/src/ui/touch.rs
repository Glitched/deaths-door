//! Presses. A finger, a mouse, and a hold are one thing here: something lights
//! up the moment it is touched, acts when let go, and may act on a hold.
//!
//! GPUI only turns a touch into a click once the finger lifts, so its buttons
//! can't light up under one.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{
    Bounds, Context, IntoElement, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent,
    Pixels, Point, Styled, Task, TouchDragEvent, TouchPhase, WeakEntity, canvas,
};

use super::motion::COOL;
use super::setup::Do;
use super::{Act, App};

/// Moving further than this, in design units, stops a hold and starts a drag.
const SLOP: f32 = 12.;

/// GPUI follows the end of a tap with a mouse click in the same place, at once.
const ECHO: Duration = Duration::from_millis(50);

/// What can be pressed on the screen being shown, filled in as it is drawn.
#[derive(Clone, Default)]
pub struct Targets(Rc<RefCell<Vec<Target>>>);

type Target = (Bounds<Pixels>, Act);

impl Targets {
    /// Makes whatever it fills pressable.
    pub fn over(&self, act: Act) -> impl IntoElement + use<> {
        let targets = self.0.clone();
        canvas(
            move |bounds, _, _| targets.borrow_mut().push((bounds, act)),
            |_, _, _, _| (),
        )
        .absolute()
        .inset_0()
    }

    pub(super) fn clear(&self) {
        self.0.borrow_mut().clear();
    }

    pub fn find(&self, act: &Act) -> Option<Bounds<Pixels>> {
        let targets = self.0.borrow();
        targets.iter().find(|(_, a)| a == act).map(|(b, _)| *b)
    }

    fn at(&self, position: Point<Pixels>) -> Option<(Bounds<Pixels>, Act)> {
        let targets = self.0.borrow();
        let last = targets.iter().rev().find(|(b, _)| b.contains(&position));
        last.cloned()
    }
}

pub struct Press {
    pub act: Act,
    bounds: Bounds<Pixels>,
    start: Point<Pixels>,
    inside: bool,
    /// When a hold began, and how long it takes.
    hold: Option<(Instant, Duration)>,
    /// The hold was reached, so letting go does nothing more.
    done: bool,
    dragging: bool,
    _timer: Option<Task<()>>,
}

impl App {
    fn press(&mut self, position: Point<Pixels>, held: bool, cx: &mut Context<Self>) -> bool {
        let Some((bounds, act)) = self.targets.at(position) else {
            return false;
        };
        let hold = act.hold();
        let timer = hold.clone().map(|(after, _)| {
            cx.spawn(async move |app, cx| {
                cx.background_executor().timer(after).await;
                let _ = app.update(cx, |app, cx| app.reach_hold(cx));
            })
        });
        self.press = Some(Press {
            act,
            bounds,
            start: position,
            inside: true,
            hold: hold.map(|(after, _)| (cx.background_executor().now(), after)),
            done: false,
            dragging: false,
            _timer: timer,
        });
        if held {
            self.reach_hold(cx);
        }
        cx.notify();
        true
    }

    fn reach_hold(&mut self, cx: &mut Context<Self>) {
        let Some(press) = &mut self.press else { return };
        if press.done || press.hold.is_none() {
            return;
        }
        press.done = true;
        press.hold = None;
        if let Some((_, act)) = press.act.hold() {
            self.act(act, cx);
        }
        cx.notify();
    }

    fn move_press(&mut self, position: Point<Pixels>, slop: Pixels, cx: &mut Context<Self>) {
        let Some(press) = &mut self.press else { return };
        if let Act::Setup(Do::Seat(seat)) = press.act {
            let by = position - press.start;
            press.dragging |= by.magnitude() > f64::from(slop);
            if press.dragging {
                // The slop is 12 units, whatever the scale.
                let unit = f32::from(slop) / SLOP;
                self.drag(seat, [by.x, by.y].map(|by| f32::from(by) / unit), cx);
            }
            return;
        }
        let inside = press.bounds.contains(&position);
        let moved = (position - press.start).magnitude() > f64::from(slop);
        if inside != press.inside || (moved && press.hold.is_some()) {
            press.inside = inside;
            if moved || !inside {
                press.hold = None;
                press._timer = None;
            }
            cx.notify();
        }
    }

    fn release(&mut self, cx: &mut Context<Self>) {
        let Some(press) = self.press.take() else {
            return;
        };
        if press.inside {
            let now = cx.background_executor().now();
            self.cooling = Some((press.act.clone(), now));
        }
        if press.dragging {
            self.let_go(cx);
        } else if press.inside && !press.done && press.act.taps() {
            self.act(press.act, cx);
        }
        cx.notify();
    }

    fn cancel_press(&mut self, cx: &mut Context<Self>) {
        if self.press.take().is_some_and(|press| press.dragging) {
            self.cancel_drag();
        }
        cx.notify();
    }

    /// What a finger is on.
    pub(super) fn under_finger(&self) -> Option<Bounds<Pixels>> {
        self.press.as_ref().map(|press| press.bounds)
    }

    /// Whether `act` is under a finger right now.
    pub(super) fn pressed(&self, act: &Act) -> bool {
        self.press
            .as_ref()
            .is_some_and(|press| press.inside && !press.done && press.act == *act)
    }

    /// How lit `act` is by a finger: at once under it, and then it cools.
    pub(super) fn warmth(&self, act: &Act) -> f32 {
        if self.pressed(act) {
            return 1.;
        }
        let cooling = self.cooling.as_ref().filter(|(cooling, _)| cooling == act);
        cooling.map_or(0., |(_, since)| 1. - self.motion.past(*since, COOL))
    }

    /// How far a hold on `act` has got.
    pub(super) fn held(&self, act: &Act, cx: &Context<Self>) -> Option<f32> {
        let press = self.press.as_ref().filter(|press| press.act == *act)?;
        let (since, after) = press.hold?;
        let now = cx.background_executor().now();
        Some((now.duration_since(since).as_secs_f32() / after.as_secs_f32()).min(1.))
    }
}

/// Watches the whole window. Goes before everything pressable.
pub fn listen(app: WeakEntity<App>, targets: Targets) -> impl IntoElement {
    canvas(
        move |_, _, _| targets.clear(),
        move |_, _, window, _| {
            let slop = window.rem_size() * (SLOP / 16.);
            let on = app.clone();
            window.on_mouse_event(move |event: &TouchDragEvent, phase, window, cx| {
                if !phase.bubble() {
                    return;
                }
                let at = event.position;
                let _ = on.update(cx, |app, cx| match event.phase {
                    TouchPhase::Started => {
                        // Claim it, or it could still become a scroll.
                        if app.press(event.start_position, false, cx) {
                            window.prevent_default();
                        }
                    }
                    TouchPhase::Moved => app.move_press(at, slop, cx),
                    TouchPhase::Ended => {
                        app.touched = Some((at, cx.background_executor().now()));
                        app.release(cx);
                    }
                    TouchPhase::Cancelled => app.cancel_press(cx),
                });
            });
            let on = app.clone();
            window.on_mouse_event(move |event: &MouseDownEvent, phase, _, cx| {
                let right = event.button == MouseButton::Right;
                if phase.bubble() && (right || event.button == MouseButton::Left) {
                    let _ = on.update(cx, |app, cx| {
                        let now = cx.background_executor().now();
                        let echo = app.touched.take().is_some_and(|(at, since)| {
                            at == event.position && now.duration_since(since) < ECHO
                        });
                        if !echo {
                            app.press(event.position, right, cx);
                        }
                    });
                }
            });
            let on = app.clone();
            window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
                if phase.bubble() && event.pressed_button.is_some() {
                    let _ = on.update(cx, |app, cx| app.move_press(event.position, slop, cx));
                }
            });
            let on = app.clone();
            window.on_mouse_event(move |_: &MouseUpEvent, phase, _, cx| {
                if phase.bubble() {
                    let _ = on.update(cx, |app, cx| app.release(cx));
                }
            });
        },
    )
    .absolute()
    .inset_0()
}
