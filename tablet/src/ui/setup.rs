//! Setting up a game: four steps, each a screen. What is decided is in the
//! `Plan`; this holds what is open, and what each press does.

mod bag;
mod players;
mod script;
mod seats;

use std::collections::HashMap;
use std::time::Instant;

use deaths_door::routes::game::GameStateResponse;
use deaths_door::script_name::ScriptName;
use gpui::{Bounds, Context, Div, KeyDownEvent, Pixels, Window, div, prelude::*, rgb};

use super::circle::Layout;
use super::field::Field;
use super::plan::{Bag, FEWEST, MOST, Plan, Regulars, Step, Table};
use super::play::Over;
use super::theme::{BUTTON_OFF, RED, SPENT, TEXT, WHITE, line, u};
use super::{Act, App, marks};

/// Everything a press can do here.
#[derive(Clone, Debug, PartialEq)]
pub enum Do {
    Go(Step),
    /// Back to the game being played.
    Resume,
    Script(ScriptName),
    /// Expect a player more or less.
    Expect(isize),
    // Players.
    Field,
    /// Add the name, or save it.
    Enter,
    /// Change who sits there, or on the seats, take them somewhere else.
    Seat(usize),
    Regular(String),
    LastGame,
    /// To the next seat, or the one before.
    Along(isize),
    Remove,
    CloseSeat,
    CloseUp,
    // The bag.
    Put(String),
    Bluff(String),
    /// Choose who this character thinks they are.
    Deceive(String),
    Believe(String),
    CloseBeliefs,
    About(String),
    CloseAbout,
    Fill,
    Empty,
    // Seats.
    PutDown,
    PutBack,
    Roles,
    Phones(bool),
    /// Whether the code for phones fills the screen.
    Code(bool),
    ShowOnPhones(bool),
    /// Whether they have seen their character on their phone.
    Seen(String, bool),
    /// Hand the tablet to them rather than to whoever is next.
    HandTo(String),
    StopHanding,
    Begin,
}

/// A player being dragged to another seat.
#[derive(Clone, Debug, PartialEq)]
pub struct Drag {
    pub from: usize,
    pub to: usize,
    pub at: [f32; 2],
}

/// The tablet is with a player, or on its way to them.
#[derive(Clone, Debug, PartialEq)]
pub struct Handing {
    pub to: String,
    /// They are looking at their character.
    pub shown: bool,
}

pub struct Setup {
    pub plan: Plan,
    pub regulars: Regulars,
    pub field: Field,
    /// What is wrong with what was typed.
    pub problem: Option<String>,
    /// The seat whose player is being changed.
    changing: Option<usize>,
    drag: Option<Drag>,
    glide: Glide,
    /// Whose belief is being chosen.
    deceiving: Option<String>,
    /// The character whose rule is shown, and where they are on the screen.
    about: Option<(String, Bounds<Pixels>)>,
    /// The player to move, and then where everyone sat before.
    lifted: Option<String>,
    moved: Option<(String, Vec<String>)>,
    roles: bool,
    phones: bool,
    code: bool,
    pub handing: Option<Handing>,
    /// To take back changes with.
    tables: Vec<Table>,
    bags: Vec<Bag>,
}

impl Setup {
    pub fn new(plan: Plan) -> Self {
        Self {
            plan,
            regulars: Regulars::default(),
            field: Field::default(),
            problem: None,
            changing: None,
            drag: None,
            glide: Glide::default(),
            deceiving: None,
            about: None,
            lifted: None,
            moved: None,
            roles: false,
            phones: false,
            code: false,
            handing: None,
            tables: Vec::new(),
            bags: Vec::new(),
        }
    }

    pub fn takes_names(&self) -> bool {
        self.plan.step == Step::Players
    }

    /// Put away what was open on the step being left.
    pub fn close(&mut self) {
        self.field = Field::default();
        self.problem = None;
        self.changing = None;
        self.drag = None;
        self.deceiving = None;
        self.about = None;
        self.lifted = None;
        self.moved = None;
        self.code = false;
    }

    /// A name was typed and neither added nor thrown away.
    pub fn is_typed(&self) -> bool {
        self.takes_names() && !self.field.text.trim().is_empty()
    }

    pub fn can_undo(&self) -> bool {
        match self.plan.step {
            Step::Players => !self.tables.is_empty(),
            Step::Characters => !self.bags.is_empty(),
            Step::Script | Step::Seats => false,
        }
    }

    pub fn undo(&mut self) -> Option<Table> {
        self.close();
        match self.plan.step {
            Step::Players => return self.tables.pop(),
            Step::Characters => {
                if let Some(bag) = self.bags.pop() {
                    *self.plan.bag_mut() = bag;
                }
            }
            Step::Script | Step::Seats => {}
        }
        None
    }

    /// Change the bag, in a way that can be taken back.
    fn rebag(&mut self, change: impl FnOnce(&mut Bag)) {
        let old = self.plan.bag();
        change(self.plan.bag_mut());
        if self.plan.bag() != old {
            self.bags.push(old);
        }
    }

    /// The seats with the one being dragged where it would go.
    fn seating(&self) -> Table {
        let mut table = self.plan.table.clone();
        if let Some(drag) = &self.drag {
            table.shift(drag.from, drag.to);
        }
        table
    }

    /// Everything that only concerns the plan. Returns new seating, which a
    /// game that was already dealt has to be told about.
    pub fn act(&mut self, act: Do) -> Option<Table> {
        self.problem = None;
        if !matches!(act, Do::Field | Do::Enter) {
            self.field.open = false;
        }
        match act {
            Do::Script(script) => {
                if script != self.plan.script {
                    self.plan.script = script;
                    self.bags.clear();
                }
            }
            Do::Expect(more) => {
                let table = &mut self.plan.table;
                let least = table.names.len().max(FEWEST);
                table.seats = table.seats.saturating_add_signed(more).clamp(least, MOST);
            }
            Do::Field => self.field.open = true,
            Do::Enter => return self.enter(),
            Do::Seat(seat) if self.plan.step == Step::Seats => return self.lift(seat),
            Do::Seat(seat) => {
                if self.changing == Some(seat) {
                    self.close();
                } else if let Some(name) = self.plan.table.names.get(seat) {
                    self.field.set(name);
                    self.changing = Some(seat);
                }
            }
            Do::Regular(name) => {
                if let Some(seat) = self.plan.table.seat(&name) {
                    self.problem = Some(format!("{name} is already in seat {}.", seat + 1));
                } else {
                    return self.add(&name);
                }
            }
            Do::LastGame => return self.reseat(Table::of(self.regulars.last.clone())),
            Do::Along(by) => {
                let count = self.plan.players() as isize;
                let from = self.changing?;
                let to = (from as isize + by).rem_euclid(count) as usize;
                let mut table = self.plan.table.clone();
                table.names.swap(from, to);
                self.changing = Some(to);
                return self.reseat(table);
            }
            Do::Remove => {
                let mut table = self.plan.table.clone();
                table.names.remove(self.changing?);
                self.close();
                return self.reseat(table);
            }
            Do::CloseSeat => self.close(),
            Do::CloseUp => {
                let mut table = self.plan.table.clone();
                table.seats = table.names.len();
                return self.reseat(table);
            }
            Do::Put(name) => {
                self.rebag(|bag| bag.toggle(&name));
                let cast = self.plan.cast();
                let bag = self.plan.bag();
                let unaware = bag.unaware(cast);
                let new = unaware.iter().find(|c| c.name == name);
                // It has to be decided at once, so ask.
                self.deceiving = match new {
                    Some(new) => Some(new.name.clone()),
                    None => {
                        let still = |who: &String| unaware.iter().any(|c| c.name == *who);
                        self.deceiving.take().filter(still)
                    }
                };
            }
            Do::Bluff(name) => self.rebag(|bag| bag.bluff(&name)),
            Do::Deceive(who) => self.deceiving = Some(who),
            Do::Believe(name) => {
                let who = self.deceiving.take()?;
                self.rebag(|bag| bag.believe(&who, &name));
            }
            Do::CloseBeliefs => self.deceiving = None,
            Do::CloseAbout => self.about = None,
            Do::Fill => {
                self.deceiving = None;
                let (cast, players) = (self.plan.cast(), self.plan.players());
                self.rebag(|bag| bag.fill(cast, players));
            }
            Do::Empty => {
                self.deceiving = None;
                self.rebag(|bag| *bag = Bag::default());
            }
            Do::PutDown => self.lifted = None,
            Do::PutBack => {
                let (_, names) = self.moved.take()?;
                let table = Table {
                    names,
                    ..self.plan.table.clone()
                };
                return Some(table);
            }
            Do::Roles => self.roles = !self.roles,
            Do::Phones(phones) => self.phones = phones,
            Do::Code(large) => self.code = large,
            Do::Seen(name, true) => self.plan.has_seen(&name),
            Do::Seen(name, false) => self.plan.has_not_seen(&name),
            Do::HandTo(to) => {
                self.hide();
                self.handing = Some(Handing { to, shown: false });
            }
            Do::StopHanding => self.handing = None,
            // These need more than the plan.
            Do::Go(_) | Do::Resume | Do::About(_) | Do::ShowOnPhones(_) | Do::Begin => {}
        }
        None
    }

    /// New seating, in a way that can be taken back.
    fn reseat(&mut self, table: Table) -> Option<Table> {
        (table != self.plan.table).then(|| {
            self.tables.push(self.plan.table.clone());
            table
        })
    }

    fn add(&mut self, name: &str) -> Option<Table> {
        match self.plan.table.name(name, None) {
            Ok(name) => {
                self.field.set("");
                let mut table = self.plan.table.clone();
                table.add(name);
                self.reseat(table)
            }
            Err(problem) => {
                self.problem = Some(problem);
                None
            }
        }
    }

    fn enter(&mut self) -> Option<Table> {
        let typed = self.field.text.clone();
        let Some(seat) = self.changing else {
            // A regular's name in their own spelling.
            let known = self.regulars.names.iter();
            let same = |name: &&String| name.to_lowercase() == typed.trim().to_lowercase();
            let name = known.clone().find(same).unwrap_or(&typed).clone();
            return self.add(&name);
        };
        match self.plan.table.name(&typed, Some(seat)) {
            Ok(name) => {
                let mut table = self.plan.table.clone();
                table.names[seat] = name;
                self.close();
                self.reseat(table)
            }
            Err(problem) => {
                self.problem = Some(problem);
                None
            }
        }
    }

    /// On the seats, a first tap takes a player and a second says where to.
    fn lift(&mut self, seat: usize) -> Option<Table> {
        let names = &self.plan.table.names;
        let tapped = names.get(seat)?.clone();
        match self.lifted.take() {
            None => {
                self.moved = None;
                self.lifted = Some(tapped);
                None
            }
            Some(lifted) => {
                let from = names.iter().position(|n| *n == lifted)?;
                self.sit(from, seat)
            }
        }
    }

    fn sit(&mut self, from: usize, to: usize) -> Option<Table> {
        let mut table = self.plan.table.clone();
        let before = table.names.clone();
        table.shift(from, to);
        if self.plan.step == Step::Players {
            return self.reseat(table);
        }
        (table.names != before).then(|| {
            self.moved = Some((before[from].clone(), before));
            table
        })
    }

    pub fn tell(&mut self, name: String, near: Bounds<Pixels>) {
        self.about = Some((name, near));
    }

    /// Whoever sits there was dragged this far from their seat.
    pub fn drag(&mut self, seat: usize, [across, down]: [f32; 2]) {
        let (count, ring) = (self.plan.players(), self.ring());
        if seat >= count {
            return;
        }
        let layout = Layout::stage(ring);
        let [x, y] = layout.seat(seat, ring);
        let at = [x + across, y + down];
        if self.drag.is_none() {
            self.close();
        }
        let near = layout.seat_at(at, ring);
        let to = near.map_or(seat, |near| near.min(count - 1));
        self.drag = Some(Drag { from: seat, to, at });
    }

    pub fn let_go(&mut self) -> Option<Table> {
        let drag = self.drag.take()?;
        self.sit(drag.from, drag.to)
    }

    /// How many places are drawn round the table.
    fn ring(&self) -> usize {
        match self.plan.step {
            Step::Seats => self.plan.players(),
            _ => self.plan.table.seats.max(self.plan.players()),
        }
    }

    /// Take over what the server says about a dealt game.
    pub fn follow(&mut self, state: &GameStateResponse) {
        let game = state.base.game_id;
        let seated = state.base.players.iter().map(|p| p.name.clone());
        self.plan.follow(seated.collect(), game);
        if !self.plan.still_dealt(Some(game)) && self.plan.step == Step::Seats {
            // Another device started another game.
            self.handing = None;
            self.close();
            self.plan.step = Step::Characters;
        }
    }
}

/// Where players are drawn on their way to new seats, by name.
#[derive(Default)]
struct Glide(HashMap<String, Track>);

struct Track {
    from: [f32; 2],
    to: [f32; 2],
    since: Option<Instant>,
}

impl Glide {
    const SECONDS: f32 = 0.18;

    /// Where to draw everyone, given where they belong. Whoever is `held`
    /// follows the finger, and glides from there when let go.
    fn places(
        &mut self,
        seats: &[(String, [f32; 2])],
        held: Option<(&str, [f32; 2])>,
        now: Instant,
        window: &Window,
    ) -> Vec<[f32; 2]> {
        self.0
            .retain(|name, _| seats.iter().any(|(n, _)| n == name));
        let mut moving = false;
        let places = seats.iter().map(|(name, seat)| {
            let track = self.0.entry(name.clone()).or_insert(Track {
                from: *seat,
                to: *seat,
                since: None,
            });
            if let Some((_, at)) = held.filter(|(held, _)| held == name) {
                *track = Track {
                    from: at,
                    to: at,
                    since: None,
                };
                return at;
            }
            let here = track.at(now);
            if track.to != *seat {
                *track = Track {
                    from: here,
                    to: *seat,
                    since: Some(now),
                };
            }
            moving |= track.moving(now);
            here
        });
        let places = places.collect();
        if moving {
            window.request_animation_frame();
        }
        places
    }
}

impl Track {
    fn progress(&self, now: Instant) -> f32 {
        let since = self.since.map(|since| now.duration_since(since));
        since.map_or(1., |time| (time.as_secs_f32() / Glide::SECONDS).min(1.))
    }

    fn moving(&self, now: Instant) -> bool {
        self.progress(now) < 1.
    }

    fn at(&self, now: Instant) -> [f32; 2] {
        let slowing = 1. - (1. - self.progress(now)).powi(3);
        let mix = |i: usize| self.from[i] + (self.to[i] - self.from[i]) * slowing;
        [mix(0), mix(1)]
    }
}

impl App {
    pub(super) fn render_setup(
        &mut self,
        state: &GameStateResponse,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let setup = self.setup();
        if let Some(handing) = setup.handing.clone() {
            return self.render_handing(state, &handing, window, cx);
        }
        if let Some(page) = self.reveal_page().filter(|_| setup.code) {
            return self.render_code(&page, window, cx);
        }
        match setup.plan.step {
            Step::Script => self.render_script(state, window, cx),
            Step::Players => self.render_players(state, window, cx),
            Step::Characters => self.render_bag(state, window, cx),
            Step::Seats => self.render_seating(state, window, cx),
        }
    }

    fn setup(&self) -> &Setup {
        let game = self.game().expect("it is being shown");
        game.setup().expect("it is being shown")
    }

    /// The four steps, and what else a step has at the top right.
    fn setup_top(&self, state: &GameStateResponse, more: Option<Div>) -> Div {
        let setup = self.setup();
        let game = Some(state.base.game_id);
        let steps = [
            (Step::Script, "Script"),
            (Step::Players, "Players"),
            (Step::Characters, "Characters"),
            (Step::Seats, "Seats"),
        ];
        let steps = steps.map(|(step, name)| {
            let here = step == setup.plan.step;
            let open = setup.plan.reaches(step, game);
            let color = match (here, open) {
                (true, _) => WHITE,
                (_, true) => TEXT,
                _ => SPENT,
            };
            let go = (open && !here).then(|| self.targets.over(Act::Setup(Do::Go(step))));
            div()
                .relative()
                .h(u(56.))
                .px(u(12.))
                .flex()
                .items_center()
                .child(line(name, if here { 26. } else { 19. }, color))
                .children(here.then(|| {
                    marks::underline(RED)
                        .absolute()
                        .left(u(10.))
                        .right(u(10.))
                        .bottom(u(4.))
                        .h(u(7.))
                }))
                .children(go)
        });
        let undo = matches!(setup.plan.step, Step::Players | Step::Characters).then(|| {
            let undo = self.small_button(Act::Undo, "Undo");
            match setup.can_undo() {
                true => undo,
                false => undo.bg(rgb(BUTTON_OFF)).opacity(0.5),
            }
        });
        let corner = self.render_failed().unwrap_or_else(|| {
            div()
                .flex()
                .flex_none()
                .gap(u(10.))
                .children(more)
                .children(undo)
                .child(self.small_button(Act::Tv, "TV"))
        });
        div()
            .h(u(72.))
            .pl(u(14.))
            .pr(u(32.))
            .flex()
            .items_center()
            .child(div().flex_1().flex().items_center().children(steps))
            .child(corner)
    }

    pub(super) fn drag(&mut self, seat: usize, by: [f32; 2], cx: &mut Context<Self>) {
        if let Some(setup) = self.game_mut().and_then(|game| game.setup_mut()) {
            setup.drag(seat, by);
            cx.notify();
        }
    }

    pub(super) fn cancel_drag(&mut self) {
        if let Some(setup) = self.game_mut().and_then(|game| game.setup_mut()) {
            setup.drag = None;
        }
    }

    pub(super) fn let_go(&mut self, cx: &mut Context<Self>) {
        let Some(game) = self.game_mut() else { return };
        let table = game.setup_mut().and_then(Setup::let_go);
        game.seat(table, cx);
        cx.notify();
    }

    /// Keys while setting up. Letters go in the field wherever it shows.
    pub(super) fn setup_key(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) -> bool {
        let Some(game) = self.game().filter(|game| game.over == Over::Nothing) else {
            return false;
        };
        let Some(setup) = game.setup() else {
            return false;
        };
        let typed = !setup.field.text.is_empty();
        let names = setup.takes_names();
        let act = match event.keystroke.key.as_str() {
            "enter" | "\n" | "\r" if names && (typed || setup.changing.is_some()) => {
                Act::Setup(Do::Enter)
            }
            "escape" | "enter" | "space" if setup.code => Act::Setup(Do::Code(false)),
            "enter" | "\n" | "\r" => Act::Main,
            "space" | " " if !names => Act::Main,
            "backspace" if names => {
                if let Some(setup) = self.game_mut().and_then(|game| game.setup_mut()) {
                    setup.field.erase();
                    setup.problem = None;
                }
                cx.notify();
                return true;
            }
            "escape" if setup.about.is_some() => Act::Setup(Do::CloseAbout),
            "escape" if setup.deceiving.is_some() => Act::Setup(Do::CloseBeliefs),
            "escape" if setup.lifted.is_some() => Act::Setup(Do::PutDown),
            "escape" if setup.handing.as_ref().is_some_and(|h| !h.shown) => {
                Act::Setup(Do::StopHanding)
            }
            "escape" if names => Act::Setup(Do::CloseSeat),
            "left" | "down" if setup.plan.step == Step::Script => Act::Setup(Do::Expect(-1)),
            "right" | "up" if setup.plan.step == Step::Script => Act::Setup(Do::Expect(1)),
            _ => {
                // While the field is open, its keyboard brings the letters.
                let letters = event.keystroke.key_char.clone();
                let open = setup.field.open;
                let Some(letters) = letters.filter(|_| names && !open) else {
                    // An open field gets it from the system.
                    return !open;
                };
                self.type_text(&letters, cx);
                return true;
            }
        };
        self.act(act, cx);
        true
    }
}
