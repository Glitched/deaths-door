//! A game in progress: the server's state, what the storyteller has open, and
//! what each press does to the game.

mod day;
mod rewind;
mod setup;

use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, Instant};

use deaths_door::game_state::Phase;
use deaths_door::night_info::NightStepOut;
use deaths_door::player::PlayerOut;
use deaths_door::routes::game::{GameStateBase, GameStateResponse};
use deaths_door::status_effect::PlayerId;
use gpui::{ActivityGuard, Bounds, Context, Pixels, ScrollHandle, Task, px};
use serde::{Deserialize, Serialize};
use serde_json::json;
use uuid::Uuid;

use super::compose::Compose;
use super::motion::{KINDLE, Motion};
use super::plan::{Plan, Table};
use super::rewind::{Before, How, Rewind};
use super::setup::Setup;
use super::sheet::{Leaf, Rename};
use super::story::Story;
use super::today::{Page, Today, View, known_alive};
use super::turn::{self, Change, Draft, Edit, Face, Picks, Tell, Turn, picked};
use super::{Act, App, SETTLE, sheet};
use crate::link::{Request, Update};
use crate::session::Session;
use crate::settings;

/// What covers part or all of the screen.
#[derive(Clone, Debug, PartialEq)]
pub enum Over {
    Nothing,
    /// A player is looking at this. Only a hold closes it.
    Card(Face),
    /// Black, until the player who saw a card has closed their eyes.
    Asleep,
    Sheet(PlayerId),
    Edit(Edit),
    /// The address for the TV.
    Tv,
    /// What a character does, beside its name.
    Rule(String, Bounds<Pixels>),
    /// Every character, or one of them.
    Characters(Option<String>),
    /// A card that is being made.
    Compose(Compose),
    /// Someone says they are the Slayer.
    Shot(Shot),
}

/// A Slayer's shot, real or not. They all look the same.
#[derive(Clone, Debug, PartialEq)]
pub struct Shot {
    pub by: PlayerId,
    pub to: Option<PlayerId>,
    /// The storyteller has it end the other way.
    pub turned: bool,
    /// It killed, and the town knows.
    pub told: bool,
}

/// The journal, on its way to the clipboard.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Copied {
    #[default]
    No,
    Yes,
    Failed,
}

/// Where the night is, when it isn't simply at the server's step.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Place {
    Step,
    /// Telling somebody what this step did to them, by its number.
    Tell(String, usize),
    /// Every step is done. The server would begin the day at its "Dawn".
    Dawn,
}

type Drafts = HashMap<String, Draft>;

/// What was decided tonight and the server doesn't hold, kept in case the app
/// is closed.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
struct Night {
    game: Uuid,
    day_number: u32,
    version: i64,
    drafts: Drafts,
    place: Place,
    #[serde(default)]
    buried: Vec<PlayerId>,
}

const NIGHT: &str = "night.json";

/// Enough to undo what came after.
#[derive(Clone)]
pub struct Checkpoint {
    version: i64,
    drafts: Drafts,
    place: Place,
    today: Today,
    /// Hands were being counted, which the server doesn't rewind.
    counting: bool,
}

/// A change that didn't happen.
pub struct Failed {
    /// "Undo"
    pub what: String,
    pub why: String,
    left: Vec<Request>,
    then: Then,
    /// It can be taken back.
    marked: bool,
}

/// What follows once the server has made a change.
#[derive(Clone)]
enum Then {
    Nothing,
    /// It isn't a change to the game itself: a hand in an open vote, or the
    /// timer. Nothing has to wait for it.
    Aside,
    /// Go to the step after this one.
    Next(String),
    /// Go to this step.
    Go(String),
    Place(Place),
    /// This death was announced.
    Announced(String),
    /// Go to this part of the day.
    View(View),
    /// The Slayer's shot killed.
    Told,
    /// The new game's characters were dealt.
    Dealt,
    /// An undo reached this.
    Restore(Box<Checkpoint>, Box<Before>),
    /// The game went back to this version.
    WentBack(i64, Box<Before>),
    PutBack(Box<Before>),
}

pub struct Game {
    id: usize,
    /// Where the plan of a new game is kept.
    folder: PathBuf,
    /// A new game, while it is being set up.
    setup: Option<Box<Setup>>,
    pub session: Session,
    pub state: Option<Rc<GameStateResponse>>,
    /// Why the connection is down, while it is.
    pub lost: Option<String>,
    pub failed: Option<Failed>,
    /// The page for the TV. Looked up again now and then, as the network changes.
    pub tv_url: Option<String>,
    pub over: Over,
    /// What is in place of an open sheet.
    pub leaf: Leaf,
    /// A card of the storyteller's own on its way: who sees it, and how the
    /// journal puts it.
    pub own_card: Option<(String, String)>,
    pub place: Place,
    pub drafts: Drafts,
    pub today: Today,
    /// Who was dead when night fell, to tell who is alive again.
    buried: Vec<PlayerId>,
    /// Secrets that show by day, until this ends.
    pub peek: Option<Task<()>>,
    /// How each player's game ended, by name, once it is over.
    pub fates: HashMap<String, String>,
    pub copied: Copied,
    /// What has happened, while something on the screen tells it.
    pub story: Option<Rc<Story>>,
    /// The point in the game it was read at.
    story_at: Option<Uuid>,
    /// Why it couldn't be read.
    pub unread: Option<String>,
    /// Going back in the game, while that is open.
    pub rewind: Option<Box<Rewind>>,
    /// A game and the copy of it that was gone back in.
    versions: Option<[Uuid; 2]>,
    past: Vec<Checkpoint>,
    /// What was undone since the last change, latest last.
    undone: Vec<Before>,
    /// The plan this game was dealt from, to go back to the seats.
    begun: Option<Plan>,
    /// Who was made dead on their sheet, and the version before that.
    killed: Option<(PlayerId, i64)>,
    /// The name being typed on a sheet.
    pub rename: Rename,
    /// This press can be taken back.
    marked: bool,
    /// Changes on their way.
    pending: usize,
    /// The same, for hands and the timer.
    aside: usize,
    /// The night as it was last kept.
    kept: Option<Night>,
    /// What the main button does, and since when.
    meaning: (String, Option<Instant>),
    pub row: ScrollHandle,
    /// The step the row at the top was last moved to.
    pub row_at: Option<usize>,
    /// Where it is scrolling to.
    pub row_to: Option<f32>,
    /// Ends with the game.
    _follow: Task<()>,
    _watch_network: Task<()>,
    _awake: Task<Option<ActivityGuard>>,
}

impl Game {
    pub fn new(id: usize, session: Session, folder: PathBuf, cx: &mut Context<App>) -> Self {
        let updates = session.updates.clone();
        let follow = cx.spawn(async move |app, cx| {
            while let Ok(update) = updates.recv().await {
                let shown = app.update(cx, |app, cx| {
                    if let Some(game) = app.game_mut() {
                        match update {
                            Update::Game(state) => game.accept(*state, cx),
                            Update::Lost(reason) => game.lost = Some(reason),
                        }
                        cx.notify();
                    }
                });
                if shown.is_err() {
                    return;
                }
            }
        });
        let watch_network = cx.spawn(async move |app, cx| {
            loop {
                cx.background_executor().timer(Duration::from_secs(5)).await;
                let checked = app.update(cx, |app, cx| {
                    if let Some(game) = app.game_mut() {
                        let url = game.session.tv_url();
                        if url != game.tv_url {
                            game.tv_url = url;
                            cx.notify();
                        }
                    }
                });
                if checked.is_err() {
                    return;
                }
            }
        });
        // The TV and other devices depend on this one while it hosts, and the
        // storyteller shouldn't have to unlock it between turns either way.
        let awake = cx.prevent_idle_sleep("A game is being played");
        let awake = cx.spawn(async move |_, _| match awake.await {
            Ok(guard) => Some(guard),
            Err(error) => {
                eprintln!("deaths-door: can't keep the tablet awake: {error}");
                None
            }
        });
        Self {
            id,
            folder,
            setup: None,
            tv_url: session.tv_url(),
            session,
            state: None,
            lost: None,
            failed: None,
            over: Over::Tv,
            leaf: Leaf::Nothing,
            own_card: None,
            place: Place::Step,
            drafts: Drafts::new(),
            today: Today::default(),
            buried: Vec::new(),
            peek: None,
            fates: HashMap::new(),
            copied: Copied::No,
            story: None,
            story_at: None,
            unread: None,
            rewind: None,
            versions: None,
            past: Vec::new(),
            undone: Vec::new(),
            begun: None,
            killed: None,
            rename: Rename::default(),
            marked: false,
            pending: 0,
            aside: 0,
            kept: None,
            meaning: (String::new(), None),
            row: ScrollHandle::new(),
            row_at: None,
            row_to: None,
            _follow: follow,
            _watch_network: watch_network,
            _awake: awake,
        }
    }

    /// Take a state from the server, unless a newer one is already shown.
    fn accept(&mut self, state: GameStateResponse, cx: &mut Context<App>) {
        let old = self.state.take();
        if let Some(old) = &old {
            let (was, is) = (&old.base, &state.base);
            // A server that restarted counts from the beginning again.
            if state.revision < old.revision && self.lost.is_none() {
                self.state = Some(old.clone());
                return;
            }
            let night = |game: &GameStateBase| (game.game_id, game.day_number, game.phase);
            if night(was) != night(is) {
                self.drafts.clear();
                self.place = Place::Step;
                // A card stays up: whoever is looking mustn't see the rest.
                self.own_card = None;
                if matches!(self.over, Over::Asleep | Over::Compose(_)) {
                    self.over = Over::Nothing;
                }
                // Not on the way back from the next morning, when some of them
                // are alive again.
                if is.phase == Phase::Night && was.day_number == is.day_number {
                    let dead = is.players.iter().filter(|p| !p.is_alive);
                    self.buried = dead.map(|p| p.id).collect();
                }
                self.new_day(is, was.phase == Phase::Night);
            }
            // Someone else changed the game, and an undo would take theirs too.
            let foreign = self.pending == 0 && was.version != is.version;
            if was.game_id != is.game_id || foreign {
                self.past.clear();
                self.undone.clear();
            }
            if foreign && let Some(rewind) = &mut self.rewind {
                rewind.undone.clear();
            }
            let about = match &self.over {
                Over::Sheet(player) => Some(*player),
                Over::Compose(card) => Some(card.to),
                _ => None,
            };
            if about.is_some_and(|player| !is.players.iter().any(|p| p.id == player)) {
                self.over = Over::Nothing;
            }
            // The name it belongs to has gone.
            let moved = was.phase != is.phase || was.current_night_step != is.current_night_step;
            if moved && matches!(self.over, Over::Rule(..)) {
                self.over = Over::Nothing;
            }
            // Another device recorded the vote, or cancelled it.
            if old.vote_in_progress.is_some() && state.vote_in_progress.is_none() && foreign {
                self.today.new_nomination();
                self.today.view = View::Counted;
            }
        } else {
            self.new_day(&state.base, false);
            self.pick_up_night(&state.base);
            self.pick_up_setup(&state.base, cx);
        }
        let same = old.as_ref();
        let same = same.filter(|old| old.base.game_id == state.base.game_id);
        self.note_looks(same.map_or(&[], |old| &old.saw_role), &state);
        let ended = |state: &GameStateResponse| (state.base.game_id, state.base.winner);
        let over = state.base.winner.is_some();
        if over && old.is_none_or(|old| ended(&old) != ended(&state)) {
            self.look_back(cx);
        }
        // One on its way from before the timer was set still has the old time.
        if self.aside == 0 {
            self.today.timer = self.today.timer.max(state.timer.seconds);
        }
        self.lost = None;
        self.state = Some(Rc::new(state));
        self.follow_vote();
        self.follow_setup();
        self.follow_story(cx);
    }

    /// What this session did, or else the last thing that happened in the game.
    /// Dealing it is the first, and can't be undone.
    pub fn can_undo(&self) -> bool {
        let story = || self.current_story().is_some_and(|s| s.things.len() > 1);
        !self.past.is_empty() || story()
    }

    /// Before a change, so that it can be undone.
    fn mark(&mut self) {
        if let Some(here) = self.checkpoint() {
            self.marked = true;
            self.past.push(here);
            self.undone.clear();
        }
    }

    /// Write down what was decided tonight, once the server has the rest.
    pub fn keep_night(&mut self) {
        let Some(state) = self.state.as_ref() else {
            return;
        };
        let game = &state.base;
        if self.pending > 0 || self.failed.is_some() || game.phase == Phase::Day {
            return;
        }
        let night = Some(Night {
            game: game.game_id,
            day_number: game.day_number,
            version: game.version,
            drafts: self.drafts.clone(),
            place: self.place.clone(),
            buried: self.buried.clone(),
        });
        if night != self.kept {
            if let Err(error) = settings::save(&self.folder, NIGHT, &night) {
                eprintln!("deaths-door: can't keep tonight's choices: {error}");
            }
            self.kept = night;
        }
    }

    /// The app was closed during this night.
    fn pick_up_night(&mut self, game: &GameStateBase) {
        let night: Option<Night> = settings::load(&self.folder, NIGHT);
        let tonight = |night: &Night| {
            let same = (night.game, night.day_number) == (game.game_id, game.day_number);
            // If less has happened, some of it was undone since.
            same && game.phase == Phase::Night && game.version >= night.version
        };
        if let Some(night) = night.filter(tonight) {
            self.drafts = night.drafts;
            self.place = night.place;
            self.buried = night.buried;
        }
    }

    /// How everything is now.
    fn checkpoint(&self) -> Option<Checkpoint> {
        let state = self.state.as_ref()?;
        Some(Checkpoint {
            version: state.base.version,
            drafts: self.drafts.clone(),
            place: self.place.clone(),
            today: self.today.clone(),
            counting: state.vote_in_progress.is_some(),
        })
    }

    fn send(&mut self, what: &str, requests: Vec<Request>, then: Then, cx: &mut Context<App>) {
        let aside = matches!(then, Then::Aside);
        *self.under_way(aside) += 1;
        self.failed = None;
        let (id, what, marked) = (self.id, what.to_string(), self.marked);
        let reply = self.session.send(requests);
        cx.spawn(async move |app, cx| {
            let reply = reply.recv().await;
            let _ = app.update(cx, |app, cx| {
                let Some(game) = app.game_mut().filter(|game| game.id == id) else {
                    return;
                };
                match reply {
                    Ok(Ok(state)) => {
                        game.accept(state, cx);
                        *game.under_way(aside) -= 1;
                        game.follow_up(then, cx);
                        game.follow_vote();
                        game.follow_setup();
                        game.keep_night();
                    }
                    Ok(Err(failure)) => {
                        *game.under_way(aside) -= 1;
                        game.failed = Some(Failed {
                            what,
                            why: failure.reason,
                            left: failure.left,
                            then,
                            marked,
                        });
                        game.follow_setup();
                    }
                    Err(_) => *game.under_way(aside) -= 1,
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn under_way(&mut self, aside: bool) -> &mut usize {
        if aside {
            &mut self.aside
        } else {
            &mut self.pending
        }
    }

    fn follow_up(&mut self, then: Then, cx: &mut Context<App>) {
        match then {
            Then::Nothing | Then::Aside => {}
            Then::Next(from) => self.next(&from, cx),
            Then::Go(step) => self.go(&step, cx),
            Then::Place(place) => self.place = place,
            Then::Announced(name) => self.today.announced(name),
            Then::View(View::Nominate) => self.today.new_nomination(),
            Then::View(view) => self.today.view = view,
            Then::Told => {
                if let Over::Shot(shot) = &mut self.over {
                    shot.told = true;
                }
            }
            Then::Dealt => self.was_dealt(),
            Then::Restore(checkpoint, before) => {
                self.restore(*checkpoint);
                self.undone.push(*before);
            }
            Then::WentBack(version, before) => self.went_back(version, *before),
            Then::PutBack(before) => self.was_put_back(*before),
        }
    }

    /// Everything the server doesn't hold, as it was.
    fn restore(&mut self, before: Checkpoint) {
        self.drafts = before.drafts;
        self.place = before.place;
        self.today = before.today;
        if let Over::Shot(shot) = &mut self.over {
            shot.told = false;
        }
    }

    fn post(
        &mut self,
        what: &str,
        path: &'static str,
        body: serde_json::Value,
        cx: &mut Context<App>,
    ) {
        self.mark();
        self.send(what, vec![Request::new(path, body)], Then::Nothing, cx);
    }

    /// The step being run, unless it is Dawn.
    pub fn step<'a>(&self, game: &'a GameStateBase) -> Option<&'a NightStepOut> {
        let mut steps = game.night_steps.iter();
        steps.find(|s| s.step.name == game.current_night_step)
    }

    pub fn draft(&self, step: &NightStepOut) -> Draft {
        self.drafts
            .get(&step.step.name)
            .cloned()
            .unwrap_or_default()
    }

    /// The steps in the row at the top. A Scarlet Woman who took over tonight
    /// is told right after the Imp, not at their own earlier step.
    pub fn row_steps<'a>(&self, game: &'a GameStateBase) -> Vec<&'a NightStepOut> {
        let told = self.drafts.get("Imp").and_then(|d| d.heir.as_ref());
        let mut steps = turn::steps(game);
        steps
            .retain(|s| s.step.name != "Scarlet Woman" || told.is_none_or(|t| !s.wake.contains(t)));
        steps
    }

    pub fn turn(&self, game: &GameStateBase) -> Turn {
        if let Some((_, tell)) = self.telling() {
            return Turn::tell(tell);
        }
        match (&self.place, self.step(game)) {
            (Place::Step, Some(step)) if step.step.name != "Dawn" => {
                Turn::new(game, step, &self.draft(step))
            }
            _ => {
                let mut dying = Vec::new();
                let mut unfinished = Vec::new();
                for step in self.row_steps(game) {
                    let draft = self.draft(step);
                    let turn = Turn::new(game, step, &draft);
                    let certain = !turn.lacks_heir();
                    let victims = turn.victims.iter().filter(|(_, dies)| *dies && certain);
                    dying.extend(victims.map(|(name, _)| name.clone()));
                    if turn.waiting && !draft.done {
                        unfinished.push(turn.title);
                    }
                }
                for (step, draft) in &self.drafts {
                    let untold = |(at, _): &(usize, &Tell)| !self.told(step, *at);
                    let untold = draft.tells.iter().enumerate().filter(untold);
                    unfinished.extend(untold.map(|(_, tell)| tell.task.clone()));
                }
                Turn::dawn(game, &dying, &unfinished)
            }
        }
    }

    /// Who has to hear of what `step` did, for the rest of the night.
    pub fn tells(&self, step: &str) -> &[Tell] {
        self.drafts.get(step).map_or(&[], |draft| &draft.tells)
    }

    /// Whether they saw their card.
    fn told(&self, step: &str, at: usize) -> bool {
        let told = self.drafts.get(&telling(step, at));
        told.is_some_and(|draft| !draft.seen.is_empty())
    }

    /// Who is being told something now, and the name of the draft for it.
    fn telling(&self) -> Option<(String, &Tell)> {
        let Place::Tell(step, at) = &self.place else {
            return None;
        };
        Some((telling(step, *at), self.tells(step).get(*at)?))
    }

    /// Who hears of what `step` did next, after whoever is being told now.
    pub fn next_tell(&self, step: &str) -> Option<usize> {
        let now = match &self.place {
            Place::Tell(here, at) if here == step => Some(*at),
            _ => None,
        };
        let mut all = 0..self.tells(step).len();
        all.find(|at| !self.told(step, *at) && now.is_none_or(|now| *at > now))
    }

    /// The draft that goes with what is on the screen.
    pub fn current_draft(&self, game: &GameStateBase) -> Draft {
        if let Some((name, _)) = self.telling() {
            return self.drafts.get(&name).cloned().unwrap_or_default();
        }
        match (&self.place, self.step(game)) {
            (Place::Step, Some(step)) => self.draft(step),
            _ => Draft::default(),
        }
    }

    fn change_draft(&mut self, change: impl FnOnce(&mut Draft)) {
        let name = match (self.telling(), &self.state) {
            (Some((name, _)), _) => name,
            (_, Some(state)) => state.base.current_night_step.clone(),
            _ => return,
        };
        change(self.drafts.entry(name).or_default());
    }

    /// Note what the main button means now. A press just after it changed was
    /// meant for what was there before.
    pub fn means(&mut self, meaning: String, now: Instant) {
        if self.meaning.0 != meaning {
            self.meaning = (meaning, Some(now));
        }
    }

    /// How far to scroll the row at the top, to see the step at `at` with one on
    /// either side.
    pub fn row_for(&self, at: usize, steps: usize) -> Option<f32> {
        let view = self.row.bounds();
        let first = self.row.bounds_for_item(at.saturating_sub(1))?;
        let last = self.row.bounds_for_item((at + 1).min(steps - 1))?;
        let here = self.row.offset().x;
        let over = (last.right() - view.right()).max(px(0.));
        let under = (view.left() - first.left()).max(px(0.));
        let most = self.row.max_offset().x;
        Some(f32::from((here - over + under).clamp(-most, px(0.))))
    }

    /// How close the main button is to taking presses.
    pub fn settling(&self, motion: &Motion) -> f32 {
        let since = self.meaning.1;
        since.map_or(1., |since| motion.past(since, KINDLE))
    }

    fn settled(&self, now: Instant) -> bool {
        let since = self.meaning.1;
        self.pending == 0 && since.is_none_or(|since| now.duration_since(since) >= SETTLE)
    }

    pub fn busy(&self) -> bool {
        self.pending > 0 || self.state.is_none()
    }

    pub fn act(&mut self, act: Act, cx: &mut Context<App>) {
        let Some(state) = self.state.clone() else {
            return;
        };
        let game = &state.base;
        let now = cx.background_executor().now();
        self.marked = false;
        self.keep_peeking(&act, cx);
        let act = match self.failed.is_some() {
            true => self.after_failure(act, cx),
            false => act,
        };
        if self.setup.is_some() && self.over == Over::Nothing {
            match act {
                Act::Main if self.settled(now) => return self.main_of_setup(&state, cx),
                Act::Undo => return self.undo_setup(cx),
                Act::Setup(act) => return self.set_up(act, &state, cx),
                Act::Tv | Act::TryAgain | Act::CloseError => {}
                _ => return,
            }
        }
        if self.rewind.is_some() && self.over == Over::Nothing {
            match act {
                Act::Main if self.settled(now) => return self.main_of_rewind(cx),
                Act::Undo => return self.undo_last(cx),
                Act::Rewind(act) => return self.rewind(act, cx),
                Act::Peek | Act::TryAgain | Act::CloseError => {}
                _ => return,
            }
        }
        match act {
            Act::FixMistake => self.open_rewind(cx),
            Act::NewGame => self.new_game(cx),
            Act::PlayAgain => self.play_again(game, cx),
            Act::Tv => self.over = Over::Tv,
            Act::Play | Act::CloseSheet => self.over = Over::Nothing,
            Act::CloseError => {
                let marked = self.failed.take().is_some_and(|failed| failed.marked);
                // It didn't happen, so take back what was expected of it.
                if let Some(before) = self.past.pop_if(|_| marked) {
                    self.restore(before);
                }
            }
            Act::TryAgain => {
                if let Some(failed) = self.failed.take() {
                    self.marked = failed.marked;
                    self.send(&failed.what, failed.left, failed.then, cx);
                }
            }
            Act::Undo => self.undo(&state, cx),
            Act::Redo => self.redo(&state, cx),
            Act::Main if self.settled(now) => self.main(&state, cx),
            Act::Back => self.back(game, cx),
            Act::Go(step) => {
                // Going on past a step carries it out, however that is done.
                let at = |name: &str| game.night_steps.iter().position(|s| s.step.name == name);
                match at(&step) > at(&game.current_night_step) && game.phase == Phase::Night {
                    true => self.leave(game, Then::Go(step), cx),
                    false => self.go(&step, cx),
                }
            }
            Act::Tell(step, at) if at < self.tells(&step).len() => {
                self.place = Place::Tell(step, at);
            }
            Act::Dawn => self.leave(game, Then::Place(Place::Dawn), cx),
            Act::Seat(player) => {
                let player = game.players.iter().find(|p| p.id == player);
                if let Some(player) = player {
                    self.tap(&state, player, cx);
                }
            }
            Act::Sheet(player) => {
                self.over = Over::Sheet(player);
                self.leaf = Leaf::Nothing;
                self.rename = Rename::default();
                self.follow_story(cx);
            }
            Act::Leaf(leaf) => {
                let open = self.leaf == leaf;
                self.leaf = if open { Leaf::Nothing } else { leaf };
                self.rename = Rename::default();
                if let (Leaf::Seat, Over::Sheet(id)) = (&self.leaf, &self.over)
                    && let Some(player) = game.players.iter().find(|p| p.id == *id)
                {
                    self.rename.field.set(&player.name);
                }
            }
            Act::Name => self.rename.field.open = true,
            Act::Rename => self.rename_player(game, cx),
            Act::Along(by) => self.move_along(game, by, cx),
            Act::RemovePlayer => self.on_sheet(
                game,
                "Removing them",
                "/players/remove",
                |p| Some(json!({ "name": p.name })),
                cx,
            ),
            Act::Become(name) => self.become_character(game, name, cx),
            Act::Characters if self.settled(now) || self.over == Over::Nothing => {
                self.over = Over::Characters(None);
            }
            Act::About(name) => self.over = Over::Characters(Some(name)),
            Act::Compose(card) => self.over = Over::Compose(card),
            Act::Answer(answer) => self.answer(game, answer),
            Act::Dies(name, dies) => {
                self.mark();
                self.change_draft(|d| {
                    d.dies.retain(|(decided, _)| *decided != name);
                    d.dies.push((name, dies));
                });
            }
            Act::Heir(name) => {
                self.mark();
                self.change_draft(|d| d.heir = Some(name));
            }
            Act::Mark(reminder) => self.change_draft(|d| {
                let same = d.marking.as_ref() == Some(&reminder);
                d.marking = (!same).then_some(reminder);
            }),
            Act::Edit(edit) => {
                let open = self.over == Over::Edit(edit);
                self.over = if open {
                    Over::Nothing
                } else {
                    Over::Edit(edit)
                };
            }
            Act::Pick(name) => self.pick(game, name, cx),
            Act::Show => {
                let turn = self.turn(game);
                let draft = self.current_draft(game);
                let face = turn.next_face(&draft).or(turn.faces.first()).cloned();
                if let Some(face) = face {
                    self.over = Over::Card(face);
                }
            }
            // Another device began the day while the card was up.
            Act::CloseCard if game.phase == Phase::Day => self.over = Over::Nothing,
            Act::CloseCard => {
                let shown = std::mem::replace(&mut self.over, Over::Asleep);
                if let (Over::Card(face), None) = (shown, &self.own_card) {
                    self.change_draft(|d| d.seen.push(face));
                }
            }
            Act::ToSleep if self.settled(now) => {
                self.over = Over::Nothing;
                if let Some((name, shown)) = self.own_card.take() {
                    let step = &game.current_night_step;
                    let shown = json!({ "step": step, "players": [name], "shown": shown });
                    return self.post("Noting that", "/game/night/shown", shown, cx);
                }
                let turn = self.turn(game);
                if turn.next_face(&self.current_draft(game)).is_none() {
                    self.finish(game, cx);
                }
            }
            Act::Alive(alive) => self.make_alive(&state, alive, cx),
            Act::Evil(evil) => {
                let side = if evil { "evil" } else { "good" };
                self.on_sheet(
                    game,
                    "Changing that",
                    "/players/set_alignment",
                    |p| {
                        (turn::is_evil(p) != evil)
                            .then(|| json!({ "name": p.name, "alignment": side }))
                    },
                    cx,
                );
            }
            Act::Reminder(reminder) => {
                let Over::Sheet(id) = self.over else { return };
                let on = game
                    .players
                    .iter()
                    .any(|p| p.id == id && p.status_effects.contains(&reminder));
                let path = if on {
                    "/players/remove_status_effect"
                } else {
                    "/players/add_status_effect"
                };
                self.on_sheet(
                    game,
                    "The reminder",
                    path,
                    |p| Some(json!({ "name": p.name, "status_effect": reminder })),
                    cx,
                );
            }
            act => self.act_by_day(&state, act, now, cx),
        }
    }

    /// What a press means while the last change hasn't happened: it is tried
    /// again, or else forgotten, so that nothing expects it to have.
    fn after_failure(&mut self, act: Act, cx: &mut Context<App>) -> Act {
        let looks = matches!(
            act,
            Act::TryAgain
                | Act::CloseError
                | Act::Tv
                | Act::Play
                | Act::CloseSheet
                | Act::Sheet(_)
                | Act::Leaf(_)
                | Act::Characters
                | Act::About(_)
                | Act::Peek
                | Act::Show
                | Act::CloseCard
                | Act::ToSleep
                | Act::Setup(_)
        );
        match act {
            Act::Main if self.over == Over::Nothing && self.setup.is_none() => Act::TryAgain,
            Act::Undo if self.setup.is_none() => Act::CloseError,
            act if looks => act,
            act => {
                if self.setup.is_none() && self.rewind.is_none() {
                    self.act(Act::CloseError, cx);
                }
                act
            }
        }
    }

    fn on_sheet(
        &mut self,
        game: &GameStateBase,
        what: &str,
        path: &'static str,
        body: impl FnOnce(&PlayerOut) -> Option<serde_json::Value>,
        cx: &mut Context<App>,
    ) {
        let Over::Sheet(id) = self.over else { return };
        let player = game.players.iter().find(|p| p.id == id);
        if let Some(body) = player.and_then(body) {
            self.post(what, path, body, cx);
        }
    }

    /// From a sheet, where a press on what is so already does nothing.
    fn make_alive(&mut self, state: &GameStateResponse, alive: bool, cx: &mut Context<App>) {
        let game = &state.base;
        let Over::Sheet(id) = self.over else { return };
        let Some(player) = game.players.iter().find(|p| p.id == id) else {
            return;
        };
        let day = game.phase == Phase::Day;
        if alive {
            // The town doesn't know yet, and to them it changes nothing.
            if player.is_alive || (day && known_alive(game, player)) {
                return;
            }
            // Pressed by mistake: undoing it also brings back the reminders
            // that ended with them.
            if self.killed == Some((id, game.version - 1)) && self.pending == 0 {
                self.killed = None;
                return self.undo(state, cx);
            }
        } else if day && !player.is_alive && known_alive(game, player) {
            let death = json!({ "player_name": player.name });
            return self.post("Announcing that", "/game/day/announce_death", death, cx);
        } else if !player.is_alive && !player.secretly_alive {
            return;
        }
        self.killed = (!alive).then_some((id, game.version));
        // The Zombuul only seems to die, until they are pressed dead again.
        let shown = !alive && turn::seems_to_die(player);
        let body = json!({ "name": player.name, "is_alive": alive, "secretly_alive": shown });
        self.post("Changing that", "/players/set_alive", body, cx);
    }

    fn rename_player(&mut self, game: &GameStateBase, cx: &mut Context<App>) {
        let Over::Sheet(id) = self.over else { return };
        let Some(seat) = game.players.iter().position(|p| p.id == id) else {
            return;
        };
        let names = game.players.iter().map(|p| p.name.clone()).collect();
        match Table::of(names).name(&self.rename.field.text, Some(seat)) {
            Ok(name) => {
                self.rename.field.open = false;
                self.rename.field.set(&name);
                let was = &game.players[seat].name;
                if name != *was {
                    let body = json!({ "name": was, "new_name": name });
                    self.post("The new name", "/players/rename", body, cx);
                }
            }
            Err(problem) => self.rename.problem = Some(problem),
        }
    }

    /// Trade seats with the player before or after them.
    fn move_along(&mut self, game: &GameStateBase, by: isize, cx: &mut Context<App>) {
        let Over::Sheet(id) = self.over else { return };
        let Some(seat) = game.players.iter().position(|p| p.id == id) else {
            return;
        };
        if self.pending > 0 {
            return;
        }
        let mut names: Vec<&str> = game.players.iter().map(|p| p.name.as_str()).collect();
        let to = (seat as isize + by).rem_euclid(names.len() as isize) as usize;
        names.swap(seat, to);
        let body = json!({ "names": names });
        self.post("The new seat", "/players/reorder", body, cx);
    }

    /// Change who a player is. One who doesn't know it, like the Drunk, also
    /// needs a character to believe in.
    fn become_character(&mut self, game: &GameStateBase, name: String, cx: &mut Context<App>) {
        let Over::Sheet(id) = self.over else { return };
        let Some(player) = game.players.iter().find(|p| p.id == id) else {
            return;
        };
        let unaware = match std::mem::take(&mut self.leaf) {
            Leaf::Believes(role) => Some(role),
            _ if sheet::UNAWARE.contains(&name.as_str()) => {
                self.leaf = Leaf::Believes(name);
                return;
            }
            _ => None,
        };
        let reminder = unaware.map(|role| format!("Is the {role}"));
        let has = |mark: &String| player.status_effects.contains(mark);
        let body = |mark: &String| json!({ "name": player.name, "status_effect": mark });
        let marks = sheet::UNAWARE.map(|role| format!("Is the {role}"));
        let gone = marks
            .iter()
            .filter(|m| has(m) && reminder.as_ref() != Some(m));
        let gone = gone.map(|m| Request::new("/players/remove_status_effect", body(m)));
        let mut requests: Vec<Request> = gone.collect();
        if player.character.name != name {
            let mut body = json!({ "name": player.name, "character": name });
            if reminder.is_some() && game.is_first_night {
                // They are an Outsider, whatever they believe.
                body["alignment"] = json!("good");
            }
            requests.push(Request::new("/players/set_character", body));
        }
        if let Some(mark) = reminder.filter(|mark| !has(mark)) {
            requests.push(Request::new("/players/add_status_effect", body(&mark)));
        }
        if !requests.is_empty() {
            self.mark();
            self.send("Changing the character", requests, Then::Nothing, cx);
        }
    }

    fn undo(&mut self, state: &GameStateResponse, cx: &mut Context<App>) {
        let game = &state.base;
        if self.pending > 0 {
            return;
        }
        if matches!(self.over, Over::Edit(_)) {
            self.over = Over::Nothing;
        }
        let undone = self.before(How::Undo);
        match self.past.pop().zip(undone) {
            Some((before, undone)) => {
                let mut requests = Vec::new();
                if before.version < game.version {
                    let to = json!({ "to_version": before.version });
                    requests.push(Request::new("/game/rewind", to));
                }
                // A rewind drops an open vote.
                let open = state.vote_in_progress.as_ref();
                let open = open.filter(|_| requests.is_empty());
                let same = before.counting == open.is_some();
                requests.extend(before.recount(open));
                if requests.is_empty() {
                    self.restore(before);
                    self.undone.push(undone);
                } else if same && before.version == game.version {
                    // Only a hand, which needn't wait for the server.
                    self.restore(before);
                    self.undone.push(undone);
                    self.send("Undo", requests, Then::Aside, cx);
                } else {
                    let then = Then::Restore(Box::new(before), Box::new(undone));
                    self.send("Undo", requests, then, cx);
                }
            }
            None => self.undo_last(cx),
        }
        self.follow_story(cx);
    }

    pub fn can_redo(&self) -> bool {
        !self.undone.is_empty() && self.pending == 0
    }

    /// Put back what was just undone.
    fn redo(&mut self, state: &GameStateResponse, cx: &mut Context<App>) {
        let Some(before) = self.undone.last().filter(|_| self.pending == 0).cloned() else {
            return;
        };
        if matches!(self.over, Over::Edit(_)) {
            self.over = Over::Nothing;
        }
        let gone = before.here.version > state.base.version;
        let open = state.vote_in_progress.as_ref().filter(|_| !gone);
        let mut requests = Vec::new();
        if gone {
            requests.push(Request::new("/game/redo", json!({})));
        }
        requests.extend(before.here.recount(open));
        if requests.is_empty() {
            self.was_put_back(before);
        } else {
            let then = Then::PutBack(Box::new(before));
            self.send("Putting it back", requests, then, cx);
        }
    }

    fn main(&mut self, state: &GameStateResponse, cx: &mut Context<App>) {
        let game = &state.base;
        if let Over::Compose(compose) = &self.over {
            let to = game.players.iter().find(|p| p.id == compose.to);
            if let (Some(to), Some((face, says))) = (to, compose.card(game)) {
                self.own_card = Some((to.name.clone(), says));
                self.over = Over::Card(face);
            }
            return;
        }
        if game.winner.is_some() || game.phase == Phase::Day {
            return self.main_by_day(state, cx);
        }
        let turn = self.turn(game);
        if turn.is_stuck() {
            return;
        }
        if !turn.waiting && turn.next_face(&self.current_draft(game)).is_some() {
            self.act(Act::Show, cx);
        } else {
            self.finish(game, cx);
        }
    }

    /// The step is done: carry out what was chosen, note it, and move on.
    fn finish(&mut self, game: &GameStateBase, cx: &mut Context<App>) {
        let step = self.step(game).filter(|s| s.step.name != "Dawn");
        match (self.place.clone(), step) {
            (Place::Tell(step, _), _) => match self.next_tell(&step) {
                Some(at) => self.place = Place::Tell(step, at),
                None => {
                    self.place = Place::Step;
                    self.next(&step, cx);
                }
            },
            (Place::Step, Some(step)) => {
                let name = step.step.name.clone();
                self.leave(game, Then::Next(name), cx);
            }
            _ => {
                self.mark();
                let mut requests = self.outcomes(game);
                requests.push(Request::new("/game/day/begin", json!({})));
                self.send("Beginning the day", requests, Then::Nothing, cx);
            }
        }
    }

    /// Leave a step forwards. Its attack happens now, and it goes in the journal.
    fn leave(&mut self, game: &GameStateBase, then: Then, cx: &mut Context<App>) {
        let step = self.step(game).filter(|_| self.place == Place::Step);
        let Some(step) = step else {
            return self.follow_up(then, cx);
        };
        let draft = self.draft(step);
        let turn = Turn::new(game, step, &draft);
        self.mark();
        let mut requests = self.outcome(game, step);
        let record = turn.record.filter(|r| draft.recorded.as_ref() != Some(r));
        if let Some(shown) = record {
            let body = json!({ "step": step.step.name, "players": step.wake, "shown": shown });
            requests.push(Request::new("/game/night/shown", body));
            self.change_draft(|d| d.recorded = Some(shown));
        }
        // Whoever it changed is told before anything else.
        let name = &step.step.name;
        let then = match self.next_tell(name) {
            Some(at) => Then::Place(Place::Tell(name.clone(), at)),
            None => then,
        };
        if requests.is_empty() {
            self.past.pop();
            return self.follow_up(then, cx);
        }
        self.send("That", requests, then, cx);
    }

    /// Everything chosen tonight that hasn't happened yet.
    fn outcomes(&mut self, game: &GameStateBase) -> Vec<Request> {
        let steps = self.row_steps(game);
        steps
            .into_iter()
            .flat_map(|step| self.outcome(game, step))
            .collect()
    }

    /// What a step's choice leads to, once: deaths, changes, a moved reminder.
    fn outcome(&mut self, game: &GameStateBase, step: &NightStepOut) -> Vec<Request> {
        let draft = self.draft(step);
        if draft.done {
            return Vec::new();
        }
        let turn = Turn::new(game, step, &draft);
        if turn.lacks_heir() {
            return Vec::new();
        }
        let mut requests: Vec<Request> = turn.changes.iter().map(change).collect();
        for (name, dies) in &turn.victims {
            if *dies {
                // The Zombuul's first death is only for show.
                let shown = turn::player(game, name).is_some_and(turn::seems_to_die);
                let body = json!({ "name": name, "is_alive": false, "secretly_alive": shown });
                requests.push(Request::new("/players/set_alive", body));
            }
        }
        if turn.exorcised {
            // Dying of it ends it.
            let healthy = turn::marked(game, step, "Poisoned").into_iter();
            let source = turn::source(game, step).map(|p| &p.name);
            let healthy = healthy.map(|name| reminder_on(name, "Poisoned", source));
            requests
                .extend(healthy.map(|body| Request::new("/players/remove_status_effect", body)));
        }
        if let (Picks::Handover(reminder), [to]) =
            (Picks::of(game, step), picked(game, step, &draft).as_slice())
        {
            let had = turn::marked(game, step, reminder);
            if had != [*to] {
                let body = |name: &str| json!({ "name": name, "status_effect": reminder, "source": step.wake.first() });
                let gone = had.iter().map(|name| body(name));
                requests.extend(gone.map(|b| Request::new("/players/remove_status_effect", b)));
                requests.push(Request::new("/players/add_status_effect", body(to)));
            }
        }
        if !requests.is_empty() || !turn.tells.is_empty() {
            let draft = self.drafts.entry(step.step.name.clone()).or_default();
            draft.done = true;
            draft.heir = turn.heir;
            draft.tells = turn.tells;
            draft.by = step.wake.first().cloned();
        }
        requests
    }

    fn next(&mut self, from: &str, cx: &mut Context<App>) {
        let Some(state) = self.state.clone() else {
            return;
        };
        // By the script's own order, as nobody may have that character now.
        let order = turn::night_order(&state.base);
        let after = order.iter().skip_while(|name| **name != from).skip(1);
        let mut steps = after.filter_map(|name| {
            let mut all = state.base.night_steps.iter();
            all.find(|s| s.step.name == *name && s.skip.is_none())
        });
        match steps.next().map(|s| s.step.name.as_str()) {
            Some("Dawn") | None => self.place = Place::Dawn,
            Some(name) => self.go(name, cx),
        }
    }

    /// Bookmark a step. Moving about isn't something to undo.
    fn go(&mut self, step: &str, cx: &mut Context<App>) {
        self.place = Place::Step;
        if matches!(self.over, Over::Edit(_)) {
            self.over = Over::Nothing;
        }
        let here = self
            .state
            .as_ref()
            .map(|s| s.base.current_night_step.as_str());
        if here != Some(step) {
            self.undone.clear();
            let request = Request::new("/game/night/phase/step", json!({ "step": step }));
            self.send("Going there", vec![request], Then::Nothing, cx);
        }
    }

    fn back(&mut self, game: &GameStateBase, cx: &mut Context<App>) {
        if self.pending > 0 || game.phase == Phase::Day {
            return;
        }
        let steps = self.row_steps(game);
        let names: Vec<&str> = steps.iter().map(|s| s.step.name.as_str()).collect();
        let at = names.iter().position(|n| *n == game.current_night_step);
        match (&self.place, at) {
            (Place::Dawn, _) | (Place::Tell(..), _) => self.place = Place::Step,
            (Place::Step, Some(at)) if at > 0 => self.go(names[at - 1], cx),
            (Place::Step, _) if self.can_unbegin(game) => self.unbegin(cx),
            _ => {}
        }
    }

    /// A name in the circle was tapped.
    fn tap(&mut self, state: &GameStateResponse, player: &PlayerOut, cx: &mut Context<App>) {
        let game = &state.base;
        if game.winner.is_some() || game.phase == Phase::Day {
            return self.tap_by_day(state, player, cx);
        }
        // Where nobody is to be chosen, a name is only there to look at.
        let Some(step) = self.step(game).filter(|_| self.place == Place::Step) else {
            return self.act(Act::Sheet(player.id), cx);
        };
        let draft = self.draft(step);
        let turn = Turn::new(game, step, &draft);
        if Picks::of(game, step).count() == 0 && turn.marks.is_empty() {
            // At dusk not everyone's eyes are closed.
            if step.step.name != "Dusk" {
                self.act(Act::Sheet(player.id), cx);
            }
            return;
        }
        if !turn.takes(&player.name) || draft.done {
            return;
        }
        let source = turn::source(game, step).map(|p| &p.name);
        if let Some(mark) = turn.marks.iter().find(|m| m.active) {
            let had = mark.on.iter().map(String::as_str).collect();
            let mut requests = move_reminder(&mark.reminder, had, player, source, 1);
            // Two marks of one step are never on the same player.
            let others = turn.marks.iter().filter(|m| m.reminder != mark.reminder);
            for other in others.filter(|m| m.on.as_ref() == Some(&player.name)) {
                let body = reminder_on(&player.name, &other.reminder, source);
                requests.insert(0, Request::new("/players/remove_status_effect", body));
            }
            self.mark();
            self.change_draft(|d| d.marking = None);
            self.send("That choice", requests, Then::Nothing, cx);
            return;
        }
        match Picks::of(game, step) {
            Picks::None => {}
            Picks::Reminder(reminder, count) => {
                let had = turn::marked(game, step, reminder);
                self.mark();
                let requests = move_reminder(reminder, had, player, source, count);
                self.send("That choice", requests, Then::Nothing, cx);
            }
            picks => {
                let count = picks.count();
                self.mark();
                // With the Mayor spared, a tap says who dies instead. Tapping
                // the Mayor again takes the whole attack back.
                if turn.instead.is_some() && !draft.picks.contains(&player.id) {
                    let on = (draft.instead != Some(player.id)).then_some(player.id);
                    let before = game.players.iter().find(|p| draft.instead == Some(p.id));
                    self.change_draft(|d| {
                        d.instead = on;
                        d.dies
                            .retain(|(name, _)| before.is_none_or(|p| p.name != *name));
                        d.heir = None;
                    });
                    return;
                }
                self.change_draft(|d| {
                    match d.picks.iter().position(|p| *p == player.id) {
                        Some(at) => {
                            d.picks.remove(at);
                        }
                        None => d.picks.push(player.id),
                    }
                    // One too many replaces the first.
                    if d.picks.len() > count {
                        d.picks.remove(0);
                    }
                    d.dies.clear();
                    d.instead = None;
                    d.heir = None;
                });
            }
        }
    }

    fn answer(&mut self, game: &GameStateBase, answer: turn::Answer) {
        let Some(step) = self.step(game) else { return };
        let draft = self.draft(step);
        let basis = turn::basis(step, &picked(game, step, &draft));
        if let Some(basis) = basis {
            self.mark();
            self.change_draft(|d| d.answer = Some((basis, answer)));
        }
    }

    /// A character was chosen, for the card or as a bluff.
    fn pick(&mut self, game: &GameStateBase, name: String, cx: &mut Context<App>) {
        match self.over {
            Over::Edit(Edit::Character) => {
                self.answer(game, turn::Answer::Character(name));
                self.over = Over::Nothing;
            }
            Over::Edit(Edit::Name) => {
                self.mark();
                self.change_draft(|d| {
                    let same = d.named.as_ref() == Some(&name);
                    d.named = (!same).then_some(name);
                    d.dies.clear();
                });
                self.over = Over::Nothing;
            }
            Over::Edit(Edit::Bluffs) => {
                let mut bluffs: Vec<&str> =
                    game.demon_bluffs.iter().map(|b| b.name.as_str()).collect();
                match bluffs.iter().position(|b| *b == name) {
                    Some(at) => {
                        bluffs.remove(at);
                    }
                    None => bluffs.push(&name),
                }
                if bluffs.len() > 3 {
                    bluffs.remove(0);
                }
                self.post(
                    "Changing the bluffs",
                    "/game/bluffs",
                    json!({ "bluffs": bluffs }),
                    cx,
                );
            }
            _ => {}
        }
    }
}

/// The name of the draft for telling somebody what `step` did.
fn telling(step: &str, at: usize) -> String {
    format!("{step}, told {at}")
}

fn change(change: &Change) -> Request {
    let side = |evil: &bool| if *evil { "evil" } else { "good" };
    match change {
        Change::Become {
            who,
            character,
            evil,
        } => Request::new(
            "/players/set_character",
            json!({ "name": who, "character": character, "alignment": side(evil) }),
        ),
        Change::Side { who, evil } => Request::new(
            "/players/set_alignment",
            json!({ "name": who, "alignment": side(evil) }),
        ),
        Change::Revive(who) => Request::new(
            "/players/set_alive",
            json!({ "name": who, "is_alive": true }),
        ),
        Change::Mark {
            on,
            reminder,
            source,
        } => Request::new(
            "/players/add_status_effect",
            reminder_on(on, reminder, Some(source)),
        ),
        Change::Unmark {
            on,
            reminder,
            source,
        } => Request::new(
            "/players/remove_status_effect",
            reminder_on(on, reminder, Some(source)),
        ),
    }
}

fn reminder_on(name: &str, reminder: &str, source: Option<&String>) -> serde_json::Value {
    json!({ "name": name, "status_effect": reminder, "source": source })
}

/// Toggle a reminder on `player`, taking it off someone if too many have it.
fn move_reminder(
    reminder: &str,
    had: Vec<&str>,
    player: &PlayerOut,
    source: Option<&String>,
    count: usize,
) -> Vec<Request> {
    let request = |path, name| Request::new(path, reminder_on(name, reminder, source));
    let remove = |name| request("/players/remove_status_effect", name);
    if had.contains(&player.name.as_str()) {
        return vec![remove(&player.name)];
    }
    let extra = (had.len() + 1).saturating_sub(count);
    let mut requests: Vec<Request> = had.into_iter().take(extra).map(remove).collect();
    requests.push(request("/players/add_status_effect", &player.name));
    requests
}
