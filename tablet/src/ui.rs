//! The screens. What is on them follows the server's state; `Act` is everything
//! a press can do, and `App::act` is where it happens.

mod card;
mod characters;
mod circle;
pub mod compose;
mod day;
pub mod ending;
mod field;
mod icons;
mod marks;
mod motion;
mod night;
pub mod plan;
mod play;
pub mod rewind;
pub mod setup;
pub mod sheet;
mod start;
pub mod story;
mod sundown;
mod theme;
pub mod today;
mod touch;
mod tracking;
pub mod turn;
mod tv;
mod vote;

use std::path::PathBuf;
use std::time::{Duration, Instant};

use deaths_door::alignment::Alignment;
use deaths_door::game_state::{ExecutionResult, JudgeRuling, Phase};
use deaths_door::routes::game::GameStateResponse;
use deaths_door::status_effect::PlayerId;
use gpui::{
    Bounds, Context, Div, FocusHandle, FontWeight, IntoElement, KeyDownEvent, Pixels, Point,
    Render, SharedString, Styled, Window, div, prelude::*, rgb,
};

use self::compose::Compose;
use self::icons::Icons;
use self::motion::Motion;
use self::play::{Game, Over, Place};
use self::setup::Do;
use self::sheet::Leaf;
use self::theme::{
    BUTTON, BUTTON_OFF, BUTTON_PRESSED, GOLD, MAIN, MAIN_PRESSED, MAIN_WAITING, SELECTED,
    SELECTED_PRESSED, TEXT, WHITE, mix, u,
};
use self::today::{Choice, View};
use self::touch::{Press, Targets};
use self::turn::{Answer, Edit};
use crate::session::Session;
use crate::settings::Settings;

/// A change of meaning under a finger shouldn't be acted on.
const SETTLE: Duration = Duration::from_millis(500);
/// Out of sight for this long, the screen comes back covered.
const AWAY: Duration = Duration::from_secs(5);

/// Everything a press can do.
#[derive(Clone, Debug, PartialEq)]
pub enum Act {
    // Choosing where the game runs.
    Here,
    Elsewhere,
    Type(char),
    Erase,
    UseAddress(String),
    Start,
    // Around the game.
    Tv,
    /// See everything that happened, and go back to any of it.
    FixMistake,
    Rewind(rewind::Do),
    /// Every character on the script, for whoever asks.
    Characters,
    /// One of them, large enough to turn round to a player.
    About(String),
    /// Change the card that is being made.
    Compose(Compose),
    Play,
    /// Choose where the game runs. It goes on until another is started.
    Leave,
    /// Back to it.
    Stay,
    Covered,
    Uncover,
    Undo,
    /// Put back what was undone.
    Redo,
    TryAgain,
    CloseError,
    // The night.
    Main,
    Back,
    Go(String),
    Dawn,
    Seat(PlayerId),
    Answer(Answer),
    /// The screen that tells somebody what a step did to them, by its number.
    Tell(String, usize),
    Dies(String, bool),
    Heir(String),
    Mark(String),
    Edit(Edit),
    Pick(String),
    Show,
    /// The middle of a card, which is held to close it.
    Card,
    CloseCard,
    ToSleep,
    /// What a character does, in a small box beside its name.
    Rule(String),
    // A player's sheet.
    Sheet(PlayerId),
    CloseSheet,
    Alive(bool),
    Evil(bool),
    Reminder(String),
    /// Something else in place of the sheet, or again for the sheet.
    Leaf(Leaf),
    /// Type a new name for them, and then use it.
    Name,
    Rename,
    /// To the next seat, or the one before.
    Along(isize),
    RemovePlayer,
    /// They are this character now, or believe they are.
    Become(String),
    /// Whether their dead vote is spent.
    DeadVote,
    Shoot,
    TurnShot,
    // The day.
    View(View),
    /// Show secrets for a moment, or hide them.
    Peek,
    /// How the player being announced was found.
    Found(usize),
    MoreWays,
    TimerRun,
    TimerAdd(i64),
    TimerSet(i64),
    /// Between a nomination and a call for a traveler's exile.
    Exile,
    HoldVote,
    CancelVote,
    Judge(JudgeRuling),
    Choose(Choice),
    /// What the execution does, or whatever the rules say.
    Fate(Option<ExecutionResult>),
    /// Execute whoever is tapped next, nominated or not.
    SomeoneElse,
    /// Who has won, when the storyteller says so.
    Wins(Alignment),
    Recount(String),
    CancelRecount,
    KeepPlaying,
    // After the game.
    RevealAll,
    HideAll,
    OtherSide,
    CopyJournal,
    // Setting up a game.
    NewGame,
    /// The same players, with new characters.
    PlayAgain,
    Setup(Do),
}

impl Act {
    /// What holding does, and after how long.
    fn hold(&self) -> Option<(Duration, Act)> {
        match self {
            Self::Seat(player) => Some((Duration::from_millis(450), Self::Sheet(*player))),
            Self::Card => Some((Duration::from_millis(600), Self::CloseCard)),
            Self::Covered => Some((Duration::from_millis(600), Self::Uncover)),
            Self::Setup(Do::Put(name) | Do::Bluff(name) | Do::Believe(name)) => {
                let about = Self::Setup(Do::About(name.clone()));
                Some((Duration::from_millis(450), about))
            }
            _ => None,
        }
    }

    fn taps(&self) -> bool {
        !matches!(self, Self::Card | Self::Covered)
    }
}

enum Screen {
    Start,
    Game(Box<Game>),
}

pub struct App {
    folder: PathBuf,
    port: u16,
    settings: Settings,
    /// On another computer rather than here.
    elsewhere: bool,
    address: String,
    error: Option<String>,
    screen: Screen,
    /// Where the game runs is being changed, while it goes on.
    leaving: bool,
    /// Hidden until held, after the tablet was put down or away.
    covered: bool,
    away_since: Option<Instant>,
    focus: FocusHandle,
    targets: Targets,
    press: Option<Press>,
    /// Where and when a finger last lifted from something pressable.
    touched: Option<(Point<Pixels>, Instant)>,
    /// What was pressed last, and when it was let go.
    cooling: Option<(Act, Instant)>,
    motion: Motion,
    /// Where the code was that is shown large.
    code_from: Option<Bounds<Pixels>>,
    /// Secrets were on the screen a moment ago.
    secrets: bool,
    /// What kind of screen this is.
    kind: String,
    /// The day or night on the screen, and whether it has only just begun.
    phase: (String, bool),
    icons: Icons,
    /// Which game's replies to take.
    games: usize,
}

impl App {
    pub fn new(folder: PathBuf, port: u16, window: &mut Window, cx: &mut Context<Self>) -> Self {
        theme::load_fonts(cx);
        let settings = Settings::load(&folder);
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        cx.observe_window_activation(window, |app, window, cx| {
            let now = cx.background_executor().now();
            if !window.is_window_active() {
                app.away_since = Some(now);
            } else if let Some(since) = app.away_since.take() {
                let playing = app.state().is_some();
                if playing && now.duration_since(since) >= AWAY {
                    app.covered = true;
                    cx.notify();
                }
            }
        })
        .detach();
        Self {
            address: settings.server.clone(),
            folder,
            port,
            settings,
            elsewhere: false,
            error: None,
            screen: Screen::Start,
            leaving: false,
            covered: false,
            away_since: None,
            focus,
            targets: Targets::default(),
            press: None,
            touched: None,
            cooling: None,
            motion: Motion::new(cx.background_executor().now()),
            code_from: None,
            secrets: false,
            kind: String::new(),
            phase: (String::new(), false),
            icons: Icons::new(),
            games: 0,
        }
    }

    fn start(&mut self, cx: &mut Context<Self>) {
        if self.stays() {
            self.leaving = false;
            return;
        }
        let session = if self.elsewhere {
            Session::connect(&self.address)
        } else {
            Session::host(&self.folder.join("games.db"), self.port)
        };
        match session {
            Ok(session) => {
                if self.elsewhere {
                    self.settings.server = self.address.trim().to_string();
                    if let Err(error) = self.settings.save(&self.folder) {
                        eprintln!("deaths-door: can't save the settings: {error}");
                    }
                }
                self.error = None;
                self.leaving = false;
                self.games += 1;
                self.screen = Screen::Game(Box::new(Game::new(
                    self.games,
                    session,
                    self.folder.clone(),
                    cx,
                )));
            }
            Err(error) => self.error = Some(error.to_string()),
        }
    }

    /// It runs here already, and is to go on doing so.
    fn stays(&self) -> bool {
        let hosting = self
            .game()
            .is_some_and(|game| game.session.hosting.is_some());
        hosting && !self.elsewhere
    }

    fn game(&self) -> Option<&Game> {
        match &self.screen {
            Screen::Game(game) => Some(game),
            Screen::Start => None,
        }
    }

    fn game_mut(&mut self) -> Option<&mut Game> {
        match &mut self.screen {
            Screen::Game(game) => Some(game),
            Screen::Start => None,
        }
    }

    /// The game being shown, once its state has arrived.
    pub fn state(&self) -> Option<&GameStateResponse> {
        self.game()?.state.as_deref()
    }

    pub fn error(&self) -> Option<&str> {
        let failed = self.game().and_then(|game| game.failed.as_ref());
        failed
            .map(|failed| failed.why.as_str())
            .or(self.error.as_deref())
    }

    /// Whether the server still has something to answer.
    pub fn busy(&self) -> bool {
        self.game().is_some_and(|game| game.busy())
    }

    /// Whether anything on the screen is still on its way somewhere.
    pub fn is_moving(&self) -> bool {
        self.motion.is_moving()
    }

    /// Where something pressable is on the screen, for tests.
    pub fn find(&self, act: &Act) -> Option<gpui::Bounds<gpui::Pixels>> {
        self.targets.find(act)
    }

    pub fn act(&mut self, act: Act, cx: &mut Context<Self>) {
        match act {
            Act::Here => self.elsewhere = false,
            Act::Elsewhere => self.elsewhere = true,
            Act::Type(letter) => self.address.push(letter),
            Act::Erase => {
                self.address.pop();
            }
            Act::UseAddress(address) => self.address = address,
            Act::Start => {
                self.start(cx);
                cx.notify();
                return;
            }
            Act::Leave => self.leaving = true,
            Act::Stay => self.leaving = false,
            Act::Uncover => self.covered = false,
            Act::Covered | Act::Card => {}
            Act::Setup(Do::About(name)) => {
                let near = self.under_finger();
                let setup = self.game_mut().and_then(Game::setup_mut);
                if let (Some(setup), Some(near)) = (setup, near) {
                    setup.tell(name, near);
                }
            }
            Act::Setup(Do::Code(true)) if self.code_from.is_none() => {
                self.code_from = self.targets.find(&act);
                return self.act(act, cx);
            }
            Act::Rule(name) => {
                let near = self.targets.find(&Act::Rule(name.clone()));
                if let (Some(game), Some(near)) = (self.game_mut(), near)
                    && game.over == Over::Nothing
                {
                    game.over = Over::Rule(name, near);
                }
            }
            act => {
                if let Some(game) = self.game_mut() {
                    game.act(act, cx);
                    game.keep_night();
                }
            }
        }
        self.error = None;
        cx.notify();
    }

    fn key_down(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let key = event.keystroke.key.as_str();
        let command = event.keystroke.modifiers.control || event.keystroke.modifiers.platform;
        // Held down, only erasing goes on.
        if self.covered || (event.is_held && key != "backspace") {
            return;
        }
        if !command && !self.leaving && self.setup_key(event, cx) {
            // It would also be typed otherwise.
            cx.stop_propagation();
            return;
        }
        if self.renames() && !command && self.rename_key(event, cx) {
            cx.stop_propagation();
            return;
        }
        let retold = self
            .game()
            .filter(|game| game.over == Over::Nothing && !self.leaving);
        if !command && let Some(act) = retold.and_then(|game| game.rewind_key(key)) {
            return self.act(act, cx);
        }
        let Some(game) = self.game().filter(|_| !self.leaving) else {
            match key {
                "enter" => self.act(Act::Start, cx),
                "escape" if self.leaving => self.act(Act::Stay, cx),
                "backspace" if self.elsewhere => self.act(Act::Erase, cx),
                _ if self.elsewhere && !command => {
                    let typed = event.keystroke.key_char.clone().unwrap_or_default();
                    for letter in typed.chars().filter(char::is_ascii_graphic) {
                        self.act(Act::Type(letter), cx);
                    }
                }
                _ => {}
            }
            return;
        };
        let act = match (key, &game.over) {
            ("z", _) if command && event.keystroke.modifiers.shift => Act::Redo,
            ("z", _) if command => Act::Undo,
            ("escape" | "enter" | "space", Over::Card(_)) => Act::CloseCard,
            ("enter" | "space", Over::Asleep) => Act::ToSleep,
            ("escape", Over::Sheet(_)) if game.leaf != Leaf::Nothing => Act::Leaf(Leaf::Nothing),
            ("escape" | "enter", Over::Sheet(_)) => Act::CloseSheet,
            ("escape" | "enter" | "space", Over::Rule(..)) => Act::CloseSheet,
            ("escape", Over::Characters(None)) => Act::CloseSheet,
            ("escape" | "enter", Over::Characters(Some(_))) => Act::Characters,
            ("escape", Over::Compose(card)) => Act::Sheet(card.to),
            ("enter", Over::Compose(_)) => Act::Main,
            ("escape", Over::Shot(shot)) if !shot.told => Act::CloseSheet,
            ("enter", Over::Shot(_)) => Act::Main,
            ("escape" | "enter", Over::Edit(edit)) => Act::Edit(*edit),
            ("enter" | "escape", Over::Tv) => game.tv_main(),
            (key, Over::Nothing) => match game.key(key) {
                Some(act) => act,
                None => return,
            },
            _ => return,
        };
        self.act(act, cx);
    }

    /// Whether something is on the screen that the town mustn't see.
    fn shows_secrets(&self) -> bool {
        let Some(game) = self.game().filter(|_| !self.covered && !self.leaving) else {
            return false;
        };
        let Some(state) = &game.state else {
            return false;
        };
        let state = &state.base;
        match (&game.over, game.setup()) {
            (Over::Tv | Over::Card(_) | Over::Asleep, _) => false,
            (_, Some(setup)) => setup.shows_roles(),
            _ if state.winner.is_some() => true,
            _ if state.phase == Phase::Day => self.peeking(),
            _ => game.place != Place::Step || state.current_night_step != "Dusk",
        }
    }

    /// Another kind of screen comes up out of the dark, and a new day or night
    /// takes longer over it. Secrets are gone at once, whatever comes next.
    fn light(&mut self) -> f32 {
        let secrets = self.shows_secrets();
        let hides = self.secrets && !secrets;
        self.secrets = secrets;
        if hides {
            self.motion.forget();
        }
        let game = self.game().filter(|_| !self.leaving);
        let state = game.and_then(|game| Some((game, &game.state.as_ref()?.base)));
        let mut phase = false;
        let kind = match state {
            _ if self.covered => "cover".into(),
            None => "start".into(),
            Some((game, state)) => match &game.over {
                Over::Tv => "tv".into(),
                Over::Card(_) => "card".into(),
                Over::Asleep => "asleep".into(),
                Over::Characters(about) => format!("characters {about:?}"),
                Over::Compose(_) => "compose".into(),
                _ if game.setup().is_some() => "setup".into(),
                _ if state.players.is_empty() => "tv".into(),
                _ if game.rewind.is_some() => "rewind".into(),
                _ => {
                    phase = true;
                    let over = state.winner.is_some();
                    format!("{:?} {} {over}", state.phase, state.day_number)
                }
            },
        };
        if self.kind != kind {
            self.kind.clone_from(&kind);
            if phase {
                self.phase = (kind.clone(), self.phase.0 != kind);
            }
        } else if hides {
            // The rest of the screen stays as it is.
            self.motion.skip();
        }
        let ease = if phase && self.phase.1 {
            motion::DAWN
        } else {
            motion::LIGHT
        };
        self.motion.enter("light", kind, ease)
    }

    /// A pressable box. Buttons have a fill and no outline.
    fn button(&self, act: Act) -> Div {
        let warm = self.warmth(&act);
        div()
            .relative()
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .rounded(u(theme::CORNER))
            .bg(rgb(mix(BUTTON, BUTTON_PRESSED, warm)))
            .text_color(rgb(TEXT))
            .child(self.targets.over(act))
    }

    /// A button for one of several settings; gold when it is the one.
    fn option(&self, act: Act, on: bool) -> Div {
        let warm = self.warmth(&act);
        self.button(act).when(on, |b| {
            b.bg(rgb(mix(SELECTED, SELECTED_PRESSED, warm)))
                .text_color(rgb(GOLD))
        })
    }

    /// The circle round what is chosen, to put over its text.
    fn ring(&self, name: &str, on: bool) -> Option<impl IntoElement + Styled + use<>> {
        let drawn = self.motion.mark("ring", name, on, motion::PEN)?;
        Some(marks::ring(GOLD, drawn).absolute())
    }

    /// The line under what is chosen from many.
    fn underline(
        &self,
        name: &str,
        on: bool,
        color: u32,
    ) -> Option<impl IntoElement + Styled + use<>> {
        let quick = motion::PEN.lasting(0.2);
        let drawn = self.motion.mark("underline", name, on, quick)?;
        Some(marks::underline(color, drawn).absolute())
    }

    /// Something new on a screen that was there already, coming down a little.
    fn come(&self, name: impl Into<String>, what: Div) -> Div {
        let part = self.motion.enter("come", name, motion::ARRIVE);
        motion::arriving(what, part, [0., -10.])
    }

    /// The one button that moves the game on, in the corner.
    fn main_button(
        &self,
        act: Act,
        text: impl Into<SharedString>,
        note: String,
        ready: bool,
        size: f32,
    ) -> Div {
        // It lights up as it starts to take presses.
        let lit = match act {
            Act::Main => self.game().map_or(1., |game| game.settling(&self.motion)),
            _ => 1.,
        };
        let fill = mix(MAIN_WAITING, MAIN, lit);
        let fill = mix(fill, MAIN_PRESSED, self.warmth(&act));
        self.button(act)
            .flex_col()
            .flex_1()
            .h(u(124.))
            .when(ready, |b| b.bg(rgb(fill)))
            .text_color(rgb(WHITE))
            .child(
                theme::line(text, size, WHITE)
                    .font_weight(FontWeight::MEDIUM)
                    .line_height(u(38.)),
            )
            .children((!note.is_empty()).then(|| theme::label(note, 18., WHITE)))
    }

    /// The main button's place while there is something else to do first.
    fn idle_button(&self, text: &'static str) -> Div {
        let text = theme::line(text, 30., 0xc9aeab);
        div()
            .h(u(124.))
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .rounded(u(theme::CORNER))
            .bg(rgb(BUTTON_OFF))
            .child(text.font_weight(FontWeight::MEDIUM).line_height(u(38.)))
    }

    /// A button in the row at the top.
    fn small_button(&self, act: Act, text: &'static str) -> Div {
        self.button(act)
            .h(u(50.))
            .px(u(18.))
            .child(theme::label(text, 19., TEXT))
    }
}

impl Render for App {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        theme::scale(window);
        self.motion
            .begin(cx.background_executor().now(), cx.reduce_motion());
        if self
            .game()
            .and_then(Game::setup)
            .is_none_or(|setup| !setup.shows_code())
        {
            self.code_from = None;
        }
        let light = self.light();
        let screen = if self.covered {
            self.render_cover(cx).into_any_element()
        } else if self.game().is_none() || self.leaving {
            self.render_start(window).into_any_element()
        } else {
            self.render_game(window, cx).into_any_element()
        };
        if self.motion.end() {
            window.request_animation_frame();
        }
        let [left, top] = theme::corner(window);
        theme::page()
            .size_full()
            .relative()
            .overflow_hidden()
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::key_down))
            .child(touch::listen(cx.weak_entity(), self.targets.clone()))
            .child(
                div()
                    .absolute()
                    .left(u(left))
                    .top(u(top))
                    .w(u(theme::WIDTH))
                    .h(u(theme::HEIGHT))
                    .overflow_hidden()
                    .opacity(light)
                    .child(screen),
            )
    }
}
