//! The live game: the circle, where things stand, and tonight's current step.

use std::f32::consts::{FRAC_PI_2, TAU};

use deaths_door::alignment::Alignment;
use deaths_door::config::resource_dir;
use deaths_door::game_state::Phase;
use deaths_door::player::PlayerOut;
use deaths_door::routes::game::GameStateResponse;
use gpui::{Context, IntoElement, Pixels, Size, div, img, prelude::*, px, rgb};

use super::card::render_step;
use super::{App, EVIL, GOLD, GOOD, Game, MUTED, PANEL, WARNING, button};

const SIDE: f32 = 440.;

impl Game {
    pub(super) fn render(&self, size: Size<Pixels>, cx: &mut Context<App>) -> impl IntoElement {
        let circle = Size {
            width: f32::from(size.width) - SIDE,
            height: f32::from(size.height),
        };
        div()
            .size_full()
            .flex()
            .child(
                div()
                    .relative()
                    .flex_1()
                    .h_full()
                    .children(self.state.iter().flat_map(|state| seats(state, circle))),
            )
            .child(
                div()
                    .id("side")
                    .w(px(SIDE))
                    .h_full()
                    .p(px(24.))
                    .flex()
                    .flex_col()
                    .gap(px(18.))
                    .overflow_y_scroll()
                    .children(self.render_connection())
                    .children(self.state.as_ref().map(render_status))
                    .children(self.state.as_ref().and_then(render_current_step))
                    .child(div().flex_1())
                    .child(self.render_tv())
                    .child(
                        button(
                            "leave",
                            if self.session.hosting.is_some() {
                                "Stop hosting"
                            } else {
                                "Disconnect"
                            },
                        )
                        .on_click(cx.listener(|app, _, _, cx| app.leave(cx))),
                    ),
            )
    }

    fn render_connection(&self) -> Option<impl IntoElement + use<>> {
        let text = match (&self.lost, &self.state) {
            (Some(reason), Some(_)) => format!("Not connected. {reason}. This may be out of date."),
            (Some(reason), None) => format!("{reason}. Still trying."),
            (None, None) => "Connecting...".to_string(),
            (None, Some(_)) => return None,
        };
        Some(panel().text_color(rgb(WARNING)).child(text))
    }

    fn render_tv(&self) -> impl IntoElement + use<> {
        let built = self.session.hosting.is_none()
            || resource_dir().join("static/app/index.html").is_file();
        let (url, about) = match &self.tv_url {
            _ if !built => (None, "The TV page isn't installed. Build the app again."),
            Some(url) => (Some(url.clone()), "Open this on the TV, on the same Wi-Fi."),
            None => (None, "Join a Wi-Fi network to use a TV."),
        };
        panel()
            .children(url.map(|url| div().text_color(rgb(GOLD)).child(url)))
            .child(div().text_size(px(17.)).text_color(rgb(MUTED)).child(about))
    }
}

pub(super) fn panel() -> gpui::Div {
    div()
        .p(px(20.))
        .flex()
        .flex_col()
        .gap(px(8.))
        .rounded(px(16.))
        .bg(rgb(PANEL))
}

fn seats(state: &GameStateResponse, area: Size<f32>) -> Vec<impl IntoElement + use<>> {
    let players = &state.base.players;
    let count = players.len().max(1) as f32;
    // As large as fits around the circle without touching.
    let token = (area.width.min(area.height) * 1.9 / (count + 6.)).clamp(56., 120.);
    let (across, down) = (
        (area.width - token) / 2. - 40.,
        (area.height - token) / 2. - 44.,
    );
    players
        .iter()
        .enumerate()
        .map(|(seat, player)| {
            let angle = seat as f32 / count * TAU - FRAC_PI_2;
            let x = area.width / 2. + across * angle.cos();
            let y = area.height / 2. + down * angle.sin();
            render_seat(player, token)
                .absolute()
                .left(px(x - token * 0.8))
                .top(px(y - token * 0.62))
        })
        .collect()
}

fn render_seat(player: &PlayerOut, token: f32) -> gpui::Div {
    let ring = match player.alignment {
        Alignment::Good => GOOD,
        Alignment::Evil => EVIL,
        _ => MUTED,
    };
    let icon = resource_dir()
        .join("static/icons")
        .join(&player.character.icon_path);
    div()
        .w(px(token * 1.6))
        .flex()
        .flex_col()
        .items_center()
        .when(!player.is_alive, |seat| seat.opacity(0.45))
        .child(
            div()
                .size(px(token))
                .rounded_full()
                .bg(rgb(0xe9dcc3))
                .border_3()
                .border_color(rgb(ring))
                .child(img(icon).size_full().grayscale(!player.is_alive)),
        )
        .child(div().truncate().child(player.name.clone()))
        .children((!player.status_effects.is_empty()).then(|| {
            div()
                .text_size(px(14.))
                .text_color(rgb(WARNING))
                .text_center()
                .child(player.status_effects.join(", "))
        }))
}

fn render_status(state: &GameStateResponse) -> impl IntoElement + use<> {
    let game = &state.base;
    let when = match (game.phase, game.is_first_night) {
        (Phase::Day, _) => format!("Day {}", game.day_number),
        (Phase::Night, true) => "First night".to_string(),
        (Phase::Night, false) => format!("Night {}", game.day_number + 1),
    };
    let seconds = state.timer.seconds;
    let timer = format!(
        "{}:{:02}{}",
        seconds / 60,
        seconds % 60,
        if state.timer.is_running {
            ""
        } else {
            " (paused)"
        }
    );
    let mut lines = vec![format!(
        "{} of {} alive, {} votes to execute",
        game.living_player_count,
        game.players.len(),
        game.votes_to_take_block
    )];
    if let Some(vote) = &state.vote_in_progress {
        lines.push(format!(
            "Voting on {}: {} of {}",
            vote.player_name, vote.votes, vote.votes_needed
        ));
    }
    if let Some(block) = &game.chopping_block {
        lines.push(format!("On the block: {}", block.player_name));
    }
    if !game.deaths_to_announce.is_empty() {
        lines.push(format!(
            "To announce: {}",
            game.deaths_to_announce.join(", ")
        ));
    }
    lines.extend(game.storyteller_note.clone());
    lines.extend(game.game_over_hint.clone());
    if let Some(winner) = game.winner {
        lines.push(format!("{winner:?} won"));
    }
    panel()
        .child(
            div()
                .flex()
                .justify_between()
                .text_size(px(28.))
                .child(div().text_color(rgb(GOLD)).child(when))
                .child(timer),
        )
        .children(lines.into_iter().map(|line| div().child(line)))
}

fn render_current_step(state: &GameStateResponse) -> Option<impl IntoElement + use<>> {
    let game = &state.base;
    if game.phase != Phase::Night {
        return None;
    }
    game.night_steps
        .iter()
        .find(|step| step.step.name == game.current_night_step)
        .map(render_step)
}
