//! A night step: who to wake, and what to show them.

use deaths_door::character::CharacterOut;
use deaths_door::night_info::{CardContent, Honesty, NightCard, NightStepOut, PickAnswer};
use gpui::{IntoElement, div, prelude::*, px, rgb};

use super::game::panel;
use super::{GOLD, MUTED, WARNING};

pub(super) fn render_step(step: &NightStepOut) -> impl IntoElement + use<> {
    let wake = (!step.wake.is_empty()).then(|| format!("Wake {}", step.wake.join(", ")));
    panel()
        .child(div().text_size(px(26.)).child(step.step.name.clone()))
        .children(step.skip.clone().map(|why| format!("Skip: {why}")))
        .children(wake)
        .children(
            step.missing
                .clone()
                .map(|missing| div().text_color(rgb(WARNING)).child(missing)),
        )
        .children(step.cards.iter().map(render_card))
        .child(
            div()
                .text_size(px(16.))
                .text_color(rgb(MUTED))
                .child(step.step.description.clone()),
        )
}

fn render_card(card: &NightCard) -> impl IntoElement + use<> {
    let honesty = match card.honesty {
        Honesty::MustBeTrue => None,
        Honesty::MayBeFalse => Some("You may lie"),
        Honesty::MustBeFalse => Some("You must lie"),
    };
    let honesty = honesty.map(|lie| {
        let options = match &card.truth {
            CardContent::Number { can_show, .. } => {
                let options: Vec<String> = can_show.iter().map(u32::to_string).collect();
                format!(" You can show {}.", options.join(", "))
            }
            _ => String::new(),
        };
        format!("{lie}: {}.{options}", card.reasons.join("; "))
    });
    let before: Vec<String> = card
        .previously_shown
        .iter()
        .map(|shown| format!("Night {}: {}", shown.night, shown.shown))
        .collect();
    div()
        .flex()
        .flex_col()
        .gap(px(4.))
        .child(div().text_color(rgb(MUTED)).child(card.title.clone()))
        .child(
            div()
                .text_size(px(28.))
                .text_color(rgb(GOLD))
                .child(describe(&card.truth)),
        )
        .children(honesty.map(|text| div().text_color(rgb(WARNING)).child(text)))
        .children((!before.is_empty()).then(|| format!("Shown before: {}", before.join(", "))))
}

/// The answer in words.
pub fn describe(content: &CardContent) -> String {
    let characters = |list: &[CharacterOut]| {
        let names: Vec<&str> = list.iter().map(|c| c.name.as_str()).collect();
        names.join(", ")
    };
    let picks = |list: &[PickAnswer]| {
        let picks: Vec<String> = list
            .iter()
            .map(|pick| format!("{} ({})", pick.player, pick.because))
            .collect();
        picks.join(", ")
    };
    match content {
        CardContent::Number { value, .. } => value.to_string(),
        CardContent::YesNo { value } => if *value { "Yes" } else { "No" }.to_string(),
        CardContent::OneOfPlayers {
            character,
            players,
            add_players,
        } => {
            let who = players.join(" or ");
            let more = match add_players {
                0 => String::new(),
                n => format!(", and {n} more of your choice"),
            };
            match character {
                Some(character) => format!("{}: {who}{more}", character.name),
                None => format!("{who}{more}"),
            }
        }
        CardContent::NoneInPlay { category } => format!("No {category:?} in play"),
        CardContent::PlayerCharacters { entries } => entries
            .iter()
            .map(|entry| format!("{} is the {}", entry.player, entry.character.name))
            .collect::<Vec<_>>()
            .join(", "),
        CardContent::Characters { characters: list } => characters(list),
        CardContent::MinionInfo { demons, minions } => {
            format!(
                "Demon: {}. Minions: {}",
                demons.join(", "),
                minions.join(", ")
            )
        }
        CardContent::DemonInfo {
            minions,
            bluffs,
            lunatics,
        } => {
            let mut text = format!(
                "Minions: {}. Not in play: {}",
                minions.join(", "),
                characters(bluffs)
            );
            if !lunatics.is_empty() {
                text += &format!(". Lunatic: {}", lunatics.join(", "));
            }
            text
        }
        CardContent::NewCharacter {
            character,
            alignment,
        } => format!("{} ({alignment:?})", character.name),
        CardContent::YesIfPicked { yes, maybe } => {
            let mut text = format!("Yes for {}", picks(yes));
            if !maybe.is_empty() {
                text += &format!(". Maybe for {}", picks(maybe));
            }
            text
        }
        CardContent::Grimoire => "The Grimoire".to_string(),
        CardContent::YouDecide { instruction } => instruction.clone(),
    }
}
