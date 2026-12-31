//! The game is over: who won, what everyone was, and showing it to the room
//! one player at a time.

use std::collections::HashMap;
use std::f32::consts::TAU;

use deaths_door::alignment::Alignment;
use deaths_door::character_type::CharacterType;
use deaths_door::game_state::{ExecutionResult, Phase};
use deaths_door::player::PlayerOut;
use deaths_door::routes::game::{EventOut, GameStateBase};
use gpui::{Context, Div, Window, div, img, prelude::*};

use super::icons::{Scale, Tone};
use super::motion::{DAWN, Drawn, HAND, LIGHT};
use super::play::Copied;
use super::theme::{
    DEAD, EVIL, GOLD, MUTED, SPENT, TEXT, WARNING, WHITE, fit, label, line, mix, u, victory,
};
use super::turn::{self, polish};
use super::{Act, App, marks};

/// How each player's game ended, by the name they have now: "Killed night 2".
/// Whoever isn't in it survived.
pub fn fates(events: &[EventOut]) -> HashMap<String, String> {
    let mut fates = HashMap::new();
    for event in events {
        let text = |field: &str| {
            event.payload[field]
                .as_str()
                .unwrap_or_default()
                .to_string()
        };
        let name = text("player_name");
        let when = format!(
            "{} {}",
            match event.phase {
                Phase::Day => "day",
                _ => "night",
            },
            event.number
        );
        match event.event_type.as_str() {
            "player_alive_set" if event.payload["is_alive"] == true => {
                fates.remove(&name);
            }
            // Only the first time counts for somebody already dead.
            "player_alive_set" => {
                let how = match event.phase {
                    Phase::Day => "Died",
                    _ => "Killed",
                };
                fates.entry(name).or_insert(format!("{how} {when}"));
            }
            "player_executed" => {
                let survived = serde_json::to_value(ExecutionResult::Survived);
                if event.payload.get("result") != survived.ok().as_ref() {
                    fates.entry(name).or_insert(format!("Executed {when}"));
                }
            }
            "exile_recorded" if event.payload["exiled"] == true => {
                fates.entry(name).or_insert(format!("Exiled {when}"));
            }
            "player_renamed" => {
                if let Some(fate) = fates.remove(&text("old_name")) {
                    fates.insert(text("new_name"), fate);
                }
            }
            "player_removed" => {
                fates.remove(&name);
            }
            _ => {}
        }
    }
    fates
}

/// Who to reveal next: round the circle, keeping the Demon for last.
pub fn next(game: &GameStateBase) -> Option<String> {
    let demon = |p: &&PlayerOut| {
        let demon = p.character.category == CharacterType::Demon;
        demon && p.true_character == p.character.name
    };
    let left = |p: &&PlayerOut| !game.revealed_players.contains(&p.name);
    let players = || game.players.iter().filter(left);
    let dead_demon = players().filter(demon).find(|p| !p.is_alive);
    let next = players().find(|p| !demon(p));
    let next = next.or(dead_demon).or_else(|| players().next());
    next.map(|p| p.name.clone())
}

impl App {
    pub(super) fn render_ending(
        &mut self,
        game: &GameStateBase,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let play = self.game().expect("it is being shown");
        let (fates, copied) = (play.fates.clone(), play.copied);
        let evil = game.winner == Some(Alignment::Evil);
        let count = game.players.len();
        let small = count > 12;
        let shown = &game.revealed_players;
        let part = !shown.is_empty() && shown.len() < count;
        let latest = shown.last().and_then(|name| turn::player(game, name));
        // Everyone at once isn't about whoever happens to be last.
        let latest = latest.filter(|_| part);

        let (icon, high) = if small { (42., 32.) } else { (60., 42.) };
        let height = icon + high + if small { 47. } else { 48. };
        let at = |seat: usize| {
            let angle = TAU / 4. + (seat as f32 + 0.5) * TAU / count.max(1) as f32;
            [678. + 572. * angle.cos(), 374. + 316. * angle.sin()]
        };
        let mut seats = Vec::new();
        let mut lamp = None;
        for (seat, player) in game.players.iter().enumerate() {
            let [x, y] = at(seat);
            let open = shown.contains(&player.name);
            let waiting = part && !open;
            let on = latest.is_some_and(|latest| latest.id == player.id);
            if on {
                lamp = Some([x, y]);
            }
            // Everyone at once goes round the circle.
            let wait = if part { 0. } else { seat as f32 * 0.035 };
            let name = &player.name;
            let slow = LIGHT.lasting(0.36);
            let opened = self.motion.fade_after(wait, "revealed", name, open, slow);
            let dimmed = self.motion.fade("dimmed", name, waiting || open, slow);
            let evil = turn::is_evil(player);
            let truth = turn::character(game, &player.true_character);
            let file = truth.map_or(player.character.icon_path.clone(), |c| c.icon_path);
            let tone = if evil { Tone::Evil } else { Tone::Bone };
            let toned = |plain: f32| {
                let dim = plain + (0.3 - plain) * dimmed;
                dim + (1. - dim) * opened
            };
            let fade = toned(if player.is_alive { 1. } else { 0.5 });
            let picture = self.icon(&file, tone, Scale::Seat, cx).map(|image| {
                let picture = img(image).absolute();
                let picture = picture.left(u(-icon / 4.)).top(u(-icon / 4.));
                picture.size(u(icon * 1.5)).opacity(fade)
            });
            let color = if player.is_alive { WHITE } else { DEAD };
            let color = mix(mix(color, SPENT, dimmed), GOLD, opened);
            let size = fit(&player.name, if small { 25. } else { 32. }, 150., window);
            let name = line(player.name.clone(), size, color)
                .relative()
                .line_height(u(high))
                .children((!player.is_alive).then(|| {
                    let strike = marks::strike(Drawn::WHOLE)
                        .absolute()
                        .left(u(-4.))
                        .right(u(-4.));
                    strike.top(u(high * 0.45)).h(u(12.))
                }))
                .children(self.ring(&player.name, on).map(|ring| {
                    let ring = ring.left(u(-18.)).right(u(-18.));
                    ring.top(u(-5.)).h(u(high + 10.))
                }));
            let team = match (evil, waiting) {
                (true, _) => EVIL,
                (_, true) => SPENT,
                _ => MUTED,
            };
            let role = polish(&player.true_character);
            let role = div()
                .mt(u(5.))
                .flex()
                .items_center()
                .gap(u(6.))
                .when(evil, |role| {
                    role.italic()
                        .child(marks::horns(EVIL).w(u(17.)).h(u(12.)).flex_none())
                })
                .child(label(role, 18., team).line_height(u(21.)));
            let fate = fates.get(&player.name).cloned();
            let fate = fate
                .unwrap_or_else(|| if player.is_alive { "Survived" } else { "Died" }.to_string());
            let fate_color = match (waiting, player.is_alive) {
                (true, _) => SPENT,
                (_, true) => WHITE,
                _ => MUTED,
            };
            let act = Act::Seat(player.id);
            seats.push(
                div()
                    .absolute()
                    .left(u(x - 80.))
                    .top(u(y - height / 2.))
                    .w(u(160.))
                    .h(u(height))
                    .flex()
                    .flex_col()
                    .items_center()
                    .when(self.pressed(&act), |seat| seat.opacity(0.7))
                    .child(self.targets.over(act))
                    .child(div().relative().flex_none().size(u(icon)).children(picture))
                    .child(name)
                    .child(role)
                    .child(label(fate, 18., fate_color).line_height(u(21.))),
            );
        }
        let lamp = lamp.map(|[x, y]| {
            let x = self.motion.follow("lamp x", "", x, HAND.to_within(0.1));
            let y = self.motion.follow("lamp y", "", y, HAND.to_within(0.1));
            let glow = img(self.icons.glow.clone()).absolute();
            glow.left(u(x - 150.))
                .top(u(y - 128.))
                .w(u(300.))
                .h(u(256.))
        });

        let (now, about, color) = match latest {
            Some(player) => {
                let role = polish(&player.true_character);
                let fate = fates.get(&player.name).cloned();
                let fate = fate.unwrap_or_else(|| "Survived".into());
                let about = if player.true_character != player.character.name {
                    format!("Thought they were the {}. {fate}.", player.character.name)
                } else {
                    format!("{fate}.")
                };
                let color = if turn::is_evil(player) { EVIL } else { WHITE };
                (format!("{}, {role}", player.name), about, color)
            }
            None if shown.is_empty() => (
                "Roles are hidden on the projector".into(),
                "It shows only the winning side.".into(),
                WHITE,
            ),
            None => (
                "Everyone is revealed".into(),
                format!("All {count} roles are on the projector."),
                WHITE,
            ),
        };
        let wins = if evil { "Evil wins" } else { "Good wins" };
        let agrees = |over: &&deaths_door::game_state::GameOver| Some(over.winner) == game.winner;
        let why = game.game_over.as_ref().filter(agrees);
        let why = why.map_or(String::new(), |over| over.why.clone());
        let middle = div()
            .absolute()
            .left(u(228.))
            .top(u(214.))
            .w(u(900.))
            .flex()
            .flex_col()
            .items_center()
            // Who won, and only then why.
            .child(victory(wins, 190., evil).opacity(self.motion.enter("won", wins, DAWN)))
            .child(line(why, 26., WHITE).opacity(self.motion.enter_after(0.5, "why", wins, DAWN)))
            .child(
                div()
                    .mt(u(24.))
                    .flex()
                    .flex_col()
                    .items_center()
                    .opacity(self.motion.enter("now", &now, LIGHT.lasting(0.3)))
                    .child(line(now, 32., color))
                    .child(label(about, 20., MUTED)),
            );

        let staying = game.players.iter();
        let staying = staying.filter(|p| p.character.category != CharacterType::Traveler);
        let staying = staying.count();
        let next = next(game);
        self.mean(format!("reveal {next:?}"), cx);
        let number = shown.len() + 1;
        let tall = |act: Act, text: &'static str, note: &str, color: u32| {
            self.button(act)
                .flex_col()
                .h(u(92.))
                .px(u(28.))
                .child(line(text, 21., TEXT))
                .children((!note.is_empty()).then(|| label(note.to_string(), 18., color)))
        };
        let copy = match copied {
            Copied::No => ("Copy the journal", "For the group chat", MUTED),
            Copied::Yes => ("Journal copied", "Paste it in the group chat", MUTED),
            Copied::Failed => ("Copy the journal", "That didn’t work. Try again.", WARNING),
        };
        let copy = tall(Act::CopyJournal, copy.0, copy.1, copy.2).w(u(300.));
        let all = if next.is_some() {
            tall(Act::RevealAll, "Reveal everyone", "", MUTED)
        } else {
            tall(Act::HideAll, "Reveal again", "", MUTED)
        };
        let main = match &next {
            Some(name) => {
                let text = format!("Reveal {name}");
                let size = fit(&text, 30., 420., window);
                let note = format!("{number} of {count} on the projector");
                self.main_button(Act::Main, text, note, true, size)
            }
            None => {
                let note = format!("Same {} players, new roles", staying);
                self.main_button(Act::PlayAgain, "Play again", note, true, 30.)
            }
        };
        let buttons = div()
            .h(u(124.))
            .pl(u(26.))
            .flex()
            .gap(u(12.))
            .child(copy)
            .children(next.is_some().then(|| {
                let same = format!("Same {staying} players");
                tall(Act::PlayAgain, "Play again", &same, MUTED).w(u(220.))
            }))
            .child(div().flex_1())
            .child(all.mr(u(8.)))
            .child(div().w(u(456.)).flex().child(main));
        let other = if evil {
            "Good won instead"
        } else {
            "Evil won instead"
        };
        let other = vec![self.small_button(Act::OtherSide, other), self.fix_button()];
        let name = match game.phase {
            Phase::Day => format!("Day {}", game.day_number),
            _ => format!("Night {}", game.day_number + 1),
        };
        let alive = format!("Game over, {} alive", game.living_player_count);
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(self.day_top(name, alive, other).flex_none())
            .child(
                div()
                    .relative()
                    .flex_1()
                    .children(lamp)
                    .child(middle)
                    .children(seats),
            )
            .child(buttons.flex_none())
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn fates_follow_deaths_returns_and_new_names() {
        let event = |event_type: &str, phase, number, payload| EventOut {
            version: 1,
            description: String::new(),
            event_type: event_type.into(),
            timestamp: String::new(),
            phase,
            number,
            payload,
        };
        let alive = |name: &str, alive: bool| json!({ "player_name": name, "is_alive": alive });
        let fates = fates(&[
            event("player_alive_set", Phase::Night, 2, alive("Ann", false)),
            event("player_alive_set", Phase::Night, 2, alive("Bo", false)),
            event("player_alive_set", Phase::Night, 3, alive("Bo", true)),
            event(
                "player_executed",
                Phase::Day,
                3,
                json!({ "player_name": "Cy", "result": "survived" }),
            ),
            event(
                "player_executed",
                Phase::Day,
                4,
                json!({ "player_name": "Di" }),
            ),
            event(
                "player_executed",
                Phase::Day,
                5,
                json!({ "player_name": "Ann" }),
            ),
            event(
                "player_renamed",
                Phase::Day,
                5,
                json!({ "old_name": "Di", "new_name": "Dee" }),
            ),
            event("player_alive_set", Phase::Day, 5, alive("Eve", false)),
        ]);
        assert_eq!(fates.len(), 3);
        assert_eq!(fates["Ann"], "Killed night 2");
        assert_eq!(fates["Dee"], "Executed day 4");
        assert_eq!(fates["Eve"], "Died day 5");
    }
}
