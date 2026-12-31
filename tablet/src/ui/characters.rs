//! The script's characters: a page of them for whoever asks what one does, one
//! large enough to turn round to a player, and the small ones to choose from.

use deaths_door::character::CharacterOut;
use deaths_door::character_type::CharacterType;
use deaths_door::routes::game::GameStateBase;
use deaths_door::scripts::get_script_by_name;
use gpui::{Bounds, Context, Div, Pixels, Window, div, img, prelude::*, rgb};

use super::icons::{Scale, Tone};
use super::motion::{ARRIVE, LIGHT};
use super::theme::{
    self, BRIGHT, BUTTON, GOLD, GROUND, HEIGHT, MUTED, SELECTED, TEXT, WHITE, WIDTH, balanced, fit,
    fit_label, in_rows, label, line, prose, title, u,
};
use super::{Act, App, turn};

/// The sizes of a character to choose, in design units.
#[derive(Clone, Copy)]
pub struct Cell {
    pub width: f32,
    pub height: f32,
    pub icon: f32,
    pub text: f32,
}

/// The characters of a kind, from Townsfolk to travelers.
struct Group {
    name: &'static str,
    characters: Vec<CharacterOut>,
}

/// Everything on the script, and the travelers who are here. Nothing in it says
/// who else is in play.
fn groups(game: &GameStateBase) -> Vec<Group> {
    let script = get_script_by_name(&game.script_name);
    let all: Vec<CharacterOut> = script.map_or(Vec::new(), |script| {
        script.characters.iter().map(|c| c.to_out()).collect()
    });
    let here = game.players.iter().map(|p| p.character.clone());
    let here: Vec<CharacterOut> = here
        .filter(|c| c.category == CharacterType::Traveler)
        .collect();
    let of = |all: &[CharacterOut], kind| {
        let some = all.iter().filter(|c| c.category == kind);
        some.cloned().collect::<Vec<_>>()
    };
    let demons = of(&all, CharacterType::Demon);
    let groups = [
        ("Townsfolk", of(&all, CharacterType::Townsfolk)),
        ("Outsiders", of(&all, CharacterType::Outsider)),
        ("Minions", of(&all, CharacterType::Minion)),
        (if demons.len() == 1 { "Demon" } else { "Demons" }, demons),
        ("Travellers here", here),
    ];
    let groups = groups.map(|(name, characters)| Group { name, characters });
    let mut groups = Vec::from(groups);
    groups.retain(|group| !group.characters.is_empty());
    groups
}

fn kind(category: &CharacterType) -> &'static str {
    match category {
        CharacterType::Townsfolk => "Townsfolk",
        CharacterType::Outsider => "Outsider",
        CharacterType::Minion => "Minion",
        CharacterType::Demon => "Demon",
        CharacterType::Traveler => "Traveller",
    }
}

impl App {
    pub(super) fn render_characters(
        &mut self,
        game: &GameStateBase,
        about: Option<&str>,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Div {
        self.mean(format!("about {about:?}"), cx);
        if let Some(character) = about.and_then(|name| turn::character(game, name)) {
            return self.render_reference(&character, window, cx);
        }
        let groups = groups(game);
        // Two lines of Townsfolk and one of the rest, unless travelers need a
        // line as well.
        let tight = groups.last().is_some_and(|g| g.name == "Travellers here");
        let (icon, gap): (f32, f32) = if tight { (80., 26.) } else { (100., 72.) };
        let height = icon + 42.;
        let others: usize = groups[1..]
            .iter()
            .filter(|g| g.name != "Travellers here")
            .map(|g| g.characters.len())
            .sum();
        let narrow = (1304. / others.max(1) as f32).min(140.);
        let travelers = if tight { 1 } else { 0 };
        let mut groups: Vec<Div> = groups
            .into_iter()
            .enumerate()
            .map(|(i, group)| {
                let cell = if i == 0 { 186. } else { narrow };
                // Drawn half as large again, and neighbours mustn't touch.
                let icon = icon.min(cell / 1.4);
                let across = if i == 0 { 7 } else { group.characters.len() };
                let characters: Vec<Div> = group
                    .characters
                    .iter()
                    .map(|c| self.reference(c, cell, icon, height, window, cx))
                    .collect();
                div()
                    .w(u(cell * across as f32))
                    .child(line(group.name, 22., MUTED).pl(u(14.)).line_height(u(30.)))
                    .child(
                        div()
                            .mt(u(22.))
                            .flex()
                            .flex_col()
                            .gap(u(20.))
                            .children(in_rows(across, characters)),
                    )
            })
            .collect();
        let travelers = groups.split_off(groups.len() - travelers);
        let others = groups.split_off(1);
        let lines = [groups, others, travelers].map(|groups| {
            let line = div().flex().justify_between();
            (!groups.is_empty()).then(|| line.children(groups))
        });
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(
                div()
                    .h(u(72.))
                    .pl(u(26.))
                    .pr(u(32.))
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(title("Characters", 52.))
                    .child(self.small_button(Act::CloseSheet, "Back to the day")),
            )
            .child(
                div()
                    .pt(u(if tight { 22. } else { 40. }))
                    .pl(u(26.))
                    .pr(u(26.))
                    .flex()
                    .flex_col()
                    .gap(u(gap))
                    .children(lines.into_iter().flatten()),
            )
    }

    /// All the same white, so a card can be turned round to a player.
    fn reference(
        &mut self,
        character: &CharacterOut,
        width: f32,
        icon: f32,
        height: f32,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let act = Act::About(character.name.clone());
        let evil = turn::is_evil_character(character);
        let image = self.icon(&character.icon_path, Tone::Card { evil }, Scale::Seat, cx);
        let pressed = self.pressed(&act);
        let name = turn::polish(&character.name);
        // A long name takes a second line before it gets too small to read.
        let whole = fit(&name, 22., width - 6., window);
        let lines: Vec<&str> = match name.split_once(' ') {
            Some((first, rest)) if whole < 18. => vec![first, rest],
            _ => vec![&name],
        };
        let sizes = lines.iter().map(|text| fit(text, 22., width - 6., window));
        let size = sizes.fold(22., f32::min);
        let leading = if lines.len() > 1 { 23. } else { 30. };
        let color = if pressed { GOLD } else { TEXT };
        let lines: Vec<Div> = lines
            .into_iter()
            .map(|text| line(text.to_string(), size, color).line_height(u(leading)))
            .collect();
        div()
            .relative()
            .w(u(width))
            .h(u(height))
            .flex()
            .flex_col()
            .items_center()
            .child(div().relative().size(u(icon)).children(image.map(|image| {
                let image = img(image).absolute();
                let image = image.left(u(-icon / 4.)).top(u(-icon / 4.));
                image.size(u(icon * 1.5))
            })))
            .child(
                div()
                    .mt(u(12.))
                    .flex()
                    .flex_col()
                    .items_center()
                    .children(lines),
            )
            .child(self.targets.over(act))
    }

    fn render_reference(
        &mut self,
        character: &CharacterOut,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let evil = turn::is_evil_character(character);
        let image = self.icon(&character.icon_path, Tone::Card { evil }, Scale::Card, cx);
        let name = turn::polish(&character.name);
        let size = fit(&name, 124., 1240., window);
        let rule = turn::polish(&character.description);
        // The longest rules are three times as long as the shortest.
        let rule_size = if rule.len() > 220 { 32. } else { 38. };
        div()
            .size_full()
            .relative()
            .flex()
            .flex_col()
            .items_center()
            .child(
                div()
                    .relative()
                    .mt(u(90.))
                    .size(u(300.))
                    .children(image.map(|image| {
                        let image = img(image).absolute().left(u(-75.)).top(u(-75.));
                        image.size(u(450.))
                    })),
            )
            .child(line(name, size, BRIGHT).mt(u(30.)).line_height(u(140.)))
            .child(line(kind(&character.category), 28., 0xc9aeab))
            .child(
                balanced(rule, rule_size, BRIGHT, 1040., window)
                    .mt(u(28.))
                    .text_center(),
            )
            .child(
                self.button(Act::Characters)
                    .absolute()
                    .right(u(32.))
                    .bottom(u(32.))
                    .w(u(176.))
                    .h(u(72.))
                    .child(line("Close", 21., TEXT)),
            )
    }

    /// What a character does, beside whatever was touched to ask. Small, so that
    /// it can't be read across the table.
    pub(super) fn render_rule(
        &mut self,
        character: &CharacterOut,
        near: Bounds<Pixels>,
        close: Act,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Div {
        const WIDE: f32 = 420.;
        let evil = turn::is_evil_character(character);
        let tone = if evil { Tone::Evil } else { Tone::Good };
        let icon = self.icon(&character.icon_path, tone, Scale::Seat, cx);
        let [left, top] = theme::on_screen(near.origin, window);
        let [right, bottom] = theme::on_screen(near.bottom_right(), window);
        // Never over the circle from the side, or the other way round.
        let x = match left < theme::STAGE {
            true => ((left + right - WIDE) / 2.).clamp(26., 456.),
            false => 904.,
        };
        let rule = turn::polish(&character.description).replace(['[', ']'], "");
        let later = rule.contains('*');
        let card = div()
            .absolute()
            .left(u(x - 8.))
            .w(u(WIDE + 16.))
            .p(u(8.))
            .bg(rgb(GROUND));
        // Over it, so that the finger doesn't cover it, if there is room.
        let part = self.motion.enter("rule", &character.name, ARRIVE);
        let near = 14. * (1. - part);
        let card = if top >= 290. {
            card.bottom(u(HEIGHT - top + 2. - near))
        } else {
            card.top(u(bottom + 2. - near))
        };
        let card = card.opacity((part * 1.25).min(1.));
        let card = card.child(
            div()
                .bg(rgb(BUTTON))
                .pt(u(18.))
                .pb(u(20.))
                .pl(u(18.))
                .pr(u(22.))
                .flex()
                .items_start()
                .gap(u(16.))
                .child(div().relative().flex_none().size(u(60.)).children(
                    icon.map(|icon| img(icon).absolute().left(u(-15.)).top(u(-15.)).size(u(90.))),
                ))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(line(turn::polish(&character.name), 28., WHITE))
                        .child(
                            label(
                                kind(&character.category),
                                18.,
                                if evil { theme::EVIL } else { MUTED },
                            )
                            .when(evil, |kind| kind.italic()),
                        )
                        .child(prose(rule, 22., BRIGHT).mt(u(10.)))
                        .children(
                            later.then(|| label("* Not on the first night", 18., MUTED).mt(u(8.))),
                        ),
                ),
        );
        let around = div()
            .absolute()
            .left_0()
            .top_0()
            .w(u(WIDTH))
            .h(u(HEIGHT))
            .child(self.targets.over(close));
        div().absolute().inset_0().child(around).child(card)
    }

    /// A small one to choose.
    pub(super) fn character_cell(
        &mut self,
        character: &CharacterOut,
        act: Act,
        on: bool,
        cell: Cell,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let evil = turn::is_evil_character(character);
        let tone = if evil { Tone::Evil } else { Tone::Bone };
        let image = self.icon(&character.icon_path, tone, Scale::Seat, cx);
        let pressed = self.pressed(&act);
        let color = match (on || pressed, evil) {
            (true, _) => GOLD,
            (_, true) => theme::EVIL,
            _ => 0xc9aeab,
        };
        let key = format!("{act:?}");
        let light = self.motion.fade("bag", &key, on, LIGHT);
        let name = turn::polish(&character.name);
        let size = fit_label(&name, cell.text, cell.width - 8., window);
        let icon = cell.icon;
        let picture = image.map(|image| {
            let image = img(image).absolute();
            let image = image.left(u(-icon / 4.)).top(u(-icon / 4.));
            image.size(u(icon * 1.5)).opacity(0.75 + 0.25 * light)
        });
        div()
            .relative()
            .w(u(cell.width))
            .h(u(cell.height))
            .flex()
            .flex_col()
            .items_center()
            .when(pressed, |cell| cell.bg(rgb(SELECTED)))
            .child(div().relative().size(u(icon)).children(picture))
            .child(
                label(name, size, color)
                    .relative()
                    .mt(u(6.))
                    .line_height(u(24.))
                    .when(evil, |name| name.italic())
                    .children(self.underline(&key, on, GOLD).map(|under| {
                        let under = under.left(u(-4.)).right(u(-4.));
                        under.bottom(u(-6.)).h(u(9.))
                    })),
            )
            .child(self.targets.over(act))
    }
}
