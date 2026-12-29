//! The screens. They are plain for now: the design is being worked out separately.

mod card;
mod game;
mod start;

use std::path::PathBuf;

use deaths_door::routes::game::GameStateResponse;
use gpui::{
    ActivityGuard, Context, FocusHandle, IntoElement, KeyDownEvent, Render, SharedString, Task,
    Window, div, prelude::*, px, rgb,
};

use crate::link::Update;
use crate::session::Session;
use crate::settings::Settings;

const BACKGROUND: u32 = 0x120f1a;
const PANEL: u32 = 0x241f33;
const TEXT: u32 = 0xe8e0d0;
const MUTED: u32 = 0xa89fb8;
const GOLD: u32 = 0xf1d9a0;
const WARNING: u32 = 0xe08a7a;
const GOOD: u32 = 0x3f6ea5;
const EVIL: u32 = 0x9c2f2f;

enum Screen {
    /// Host or connect.
    Start,
    /// Typing a server's address.
    Address,
    Game(Box<Game>),
}

struct Game {
    session: Session,
    state: Option<GameStateResponse>,
    /// Why the connection is down, while it is.
    lost: Option<String>,
    /// The page for the TV. Looked up again now and then, as the network changes.
    tv_url: Option<String>,
    /// Ends with the game.
    _follow: Task<()>,
    _watch_network: Task<()>,
    _awake: Task<Option<ActivityGuard>>,
}

pub struct App {
    folder: PathBuf,
    port: u16,
    settings: Settings,
    address: String,
    error: Option<String>,
    screen: Screen,
    focus: FocusHandle,
}

impl App {
    pub fn new(folder: PathBuf, port: u16, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let settings = Settings::load(&folder);
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        Self {
            address: settings.server.clone(),
            folder,
            port,
            settings,
            error: None,
            screen: Screen::Start,
            focus,
        }
    }

    pub fn host(&mut self, cx: &mut Context<Self>) {
        let session = Session::host(&self.folder.join("games.db"), self.port);
        self.open(session, cx);
    }

    pub fn connect(&mut self, cx: &mut Context<Self>) {
        let session = Session::connect(&self.address);
        if session.is_ok() {
            self.settings.server = self.address.clone();
            if let Err(error) = self.settings.save(&self.folder) {
                eprintln!("deaths-door: can't save the settings: {error}");
            }
        }
        self.open(session, cx);
    }

    fn open(&mut self, session: anyhow::Result<Session>, cx: &mut Context<Self>) {
        match session {
            Ok(session) => {
                self.error = None;
                self.screen = Screen::Game(Box::new(Game::new(session, cx)));
            }
            Err(error) => self.error = Some(error.to_string()),
        }
        cx.notify();
    }

    /// Close the game, and stop hosting it.
    pub fn leave(&mut self, cx: &mut Context<Self>) {
        self.screen = Screen::Start;
        cx.notify();
    }

    pub fn enter_address(&mut self, cx: &mut Context<Self>) {
        self.error = None;
        self.screen = Screen::Address;
        cx.notify();
    }

    fn back(&mut self, cx: &mut Context<Self>) {
        self.error = None;
        self.leave(cx);
    }

    fn type_text(&mut self, text: &str, cx: &mut Context<Self>) {
        self.error = None;
        self.address
            .extend(text.chars().filter(|c| c.is_ascii_graphic()));
        cx.notify();
    }

    fn erase(&mut self, cx: &mut Context<Self>) {
        self.error = None;
        self.address.pop();
        cx.notify();
    }

    fn key_down(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        if !matches!(self.screen, Screen::Address) {
            return;
        }
        match event.keystroke.key.as_str() {
            "backspace" => self.erase(cx),
            "enter" => self.connect(cx),
            "escape" => self.back(cx),
            _ => {
                if let Some(text) = event.keystroke.key_char.clone() {
                    self.type_text(&text, cx);
                }
            }
        }
    }

    /// The game being shown, once its state has arrived.
    pub fn state(&self) -> Option<&GameStateResponse> {
        match &self.screen {
            Screen::Game(game) => game.state.as_ref(),
            _ => None,
        }
    }

    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }
}

impl Game {
    fn new(session: Session, cx: &mut Context<App>) -> Self {
        let updates = session.updates.clone();
        let follow = cx.spawn(async move |app, cx| {
            while let Ok(update) = updates.recv().await {
                let shown = app.update(cx, |app, cx| {
                    if let Screen::Game(game) = &mut app.screen {
                        match update {
                            Update::Game(state) => {
                                game.state = Some(*state);
                                game.lost = None;
                            }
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
                cx.background_executor()
                    .timer(std::time::Duration::from_secs(5))
                    .await;
                let checked = app.update(cx, |app, cx| {
                    if let Screen::Game(game) = &mut app.screen {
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
            tv_url: session.tv_url(),
            session,
            state: None,
            lost: None,
            _follow: follow,
            _watch_network: watch_network,
            _awake: awake,
        }
    }
}

impl Render for App {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let screen = match &self.screen {
            Screen::Start => self.render_start(cx).into_any_element(),
            Screen::Address => self.render_address(cx).into_any_element(),
            Screen::Game(game) => game.render(window.viewport_size(), cx).into_any_element(),
        };
        div()
            .size_full()
            .bg(rgb(BACKGROUND))
            .text_color(rgb(TEXT))
            .text_size(px(20.))
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::key_down))
            .child(screen)
    }
}

/// A button large enough for a thumb.
fn button(
    id: impl Into<SharedString>,
    label: impl Into<SharedString>,
) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id.into())
        .min_h(px(64.))
        .px(px(28.))
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(14.))
        .bg(rgb(PANEL))
        .text_size(px(22.))
        .cursor_pointer()
        .active(|style| style.opacity(0.6))
        .child(label.into())
}
