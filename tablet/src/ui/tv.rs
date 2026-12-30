//! The way in: what to open on the TV, and the game to go on with.

use deaths_door::config::resource_dir;
use deaths_door::game_state::Phase;
use deaths_door::routes::game::GameStateBase;
use deaths_door::script_name::ScriptName;
use gpui::{Div, Window, div, prelude::*};

use super::play::Game;
use super::start::with_title;
use super::theme::{BRIGHT, MUTED, SIDE, TEXT, WHITE, balanced, fit, line, prose, u};
use super::{Act, App};

impl Game {
    /// What the main button does where the TV's address is.
    pub fn tv_main(&self) -> Act {
        let playing = self.state.as_ref().is_some_and(|state| {
            let game = &state.base;
            !game.players.is_empty() && game.winner.is_none()
        });
        if self.setup().is_some() || playing {
            Act::Play
        } else {
            Act::NewGame
        }
    }
}

fn when(game: &GameStateBase) -> String {
    match game.phase {
        Phase::Day => format!("day {}", game.day_number),
        _ => format!("night {}", game.day_number + 1),
    }
}

impl App {
    /// What to open on the TV. Also what shows until the game has arrived.
    pub(super) fn render_tv(&self, window: &Window) -> Div {
        let game = self.game().expect("it is being shown");
        let hosting = game.session.hosting.is_some();
        let built = !hosting || resource_dir().join("static/app/index.html").is_file();
        let (address, about) = match &game.tv_url {
            _ if !built => (None, "The TV page is missing. Build the app again."),
            Some(url) => (
                Some(url.trim_start_matches("http://").to_string()),
                "Type it into the TV’s browser. Both need to be on the same Wi-Fi.",
            ),
            None => (
                None,
                "Join a Wi-Fi network to use a TV. The game works without one.",
            ),
        };
        let left = div()
            .pt(u(28.))
            .pl(u(26.))
            .pr(u(20.))
            .child(line("Open this on the TV", 26., MUTED))
            .children(address.map(|address| {
                let size = fit(&address, 68., 840., window);
                line(address, size, WHITE).mt(u(4.)).line_height(u(88.))
            }))
            .child(prose(about, 26., BRIGHT).mt(u(14.)));

        let state = game.state.as_ref().map(|state| &state.base);
        let setting_up = game.setup().is_some();
        let (head, say) = match (&game.lost, state) {
            (Some(reason), _) => (
                "No connection",
                format!("{}. Trying again.", super::turn::polish(reason)),
            ),
            (None, None) => ("Connecting", "This takes a moment.".into()),
            (None, Some(_)) if setting_up => (
                "Setting up a game",
                "What you have chosen so far is kept.".into(),
            ),
            (None, Some(_)) if !hosting && state.is_some_and(|g| g.players.is_empty()) => {
                ("Connected", "Start a new game.".into())
            }
            (None, Some(game)) if game.players.is_empty() => (
                "The tablet is running the game",
                "Start a new one whenever you are ready.".into(),
            ),
            (None, Some(game)) => {
                let script = ScriptName::from_str(&game.script_name);
                let script = script.map_or(game.script_name.as_str(), |s| s.display());
                let players = game.players.len();
                let (head, end) = match game.winner {
                    Some(_) => ("The game is over", ""),
                    None => ("There is a saved game", " Carry on, or start a new one."),
                };
                (head, format!("{script}, with {players} players.{end}"))
            }
        };
        let right = div()
            .pt(u(20.))
            .pl(u(20.))
            .pr(u(32.))
            .flex()
            .flex_col()
            .items_start()
            .gap(u(20.))
            .child(balanced(head, 48., WHITE, SIDE, window).line_height(u(54.)))
            .child(balanced(say, 26., BRIGHT, SIDE, window))
            .child(self.button(Act::Leave).h(u(60.)).px(u(20.)).child(line(
                "Change where it runs",
                21.,
                TEXT,
            )));

        let other = |act: Act, text: &'static str| {
            let button = self.button(act).h(u(76.)).ml(u(20.)).mr(u(32.)).mb(u(20.));
            button.child(line(text, 23., TEXT))
        };
        let buttons = state.map(|base| {
            let text = match game.tv_main() {
                Act::NewGame => "New game".to_string(),
                _ if setting_up => "Back to the new game".into(),
                _ => format!("Go to {}", when(base)),
            };
            let over = base.winner.is_some();
            let second = match (setting_up, over) {
                (true, _) => None,
                (_, true) => Some(other(Act::Play, "See how it ended")),
                _ if base.players.is_empty() => None,
                _ => Some(other(Act::NewGame, "New game")),
            };
            let main = self.main_button(game.tv_main(), text, String::new(), true, 30.);
            div().children(second).child(div().flex().child(main))
        });
        with_title(left, right, buttons.unwrap_or_else(|| div().h(u(124.))))
    }
}
