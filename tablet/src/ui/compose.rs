//! A card of the storyteller's own making, for what no step of the night
//! covers.

use deaths_door::alignment::Alignment;
use deaths_door::character::CharacterOut;
use deaths_door::character_type::CharacterType;
use deaths_door::routes::game::GameStateBase;
use deaths_door::status_effect::PlayerId;
use gpui::{Context, Div, Window, div, prelude::*, rgb};

use super::characters::Cell;
use super::start::frame;
use super::theme::{
    BRIGHT, GOLD, MUTED, SIDE, TEXT, WIDTH, fit, fit_label, headline, in_rows, label, line, prose,
    title, u,
};
use super::turn::{self, Edit, Face, list, pictures, polish, text};
use super::{Act, App, marks};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    ThisPlayer,
    ChoseYou,
    YouAre,
    YourSide,
    Number,
    YesNo,
    TheDemon,
    YourMinions,
    NotInPlay,
    UseAbility,
}

impl Kind {
    pub const ALL: [Self; 10] = [
        Self::ThisPlayer,
        Self::YouAre,
        Self::Number,
        Self::YesNo,
        Self::ChoseYou,
        Self::YourSide,
        Self::TheDemon,
        Self::YourMinions,
        Self::NotInPlay,
        Self::UseAbility,
    ];

    fn name(self) -> &'static str {
        match self {
            Self::ThisPlayer => "This player is",
            Self::ChoseYou => "This character chose you",
            Self::YouAre => "You are",
            Self::YourSide => "You are good or evil",
            Self::Number => "Number",
            Self::YesNo => "Yes or no",
            Self::TheDemon => "This is the Demon",
            Self::YourMinions => "These are your Minions",
            Self::NotInPlay => "Not in play",
            Self::UseAbility => "Use your ability?",
        }
    }

    /// Whether it names a character.
    fn names(self) -> bool {
        matches!(self, Self::ThisPlayer | Self::ChoseYou | Self::YouAre)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Compose {
    /// Who it is for.
    pub to: PlayerId,
    pub kind: Kind,
    pub character: Option<String>,
    pub number: u32,
    /// Yes, or evil.
    pub yes: bool,
}

impl Compose {
    pub fn new(game: &GameStateBase, to: PlayerId) -> Self {
        let player = game.players.iter().find(|p| p.id == to);
        Self {
            to,
            kind: Kind::ThisPlayer,
            character: None,
            number: 0,
            // For their side, which they most likely need to know anew.
            yes: player.is_some_and(|p| p.alignment == Alignment::Evil),
        }
    }

    /// The card, and how the journal puts it. `None` while something is missing.
    pub fn card(&self, game: &GameStateBase) -> Option<(Face, String)> {
        let card = |parts, says: String| Some((Face::Card(parts), says));
        let character = || turn::character(game, self.character.as_ref()?);
        let one = |lead: &str, says: &str| {
            let character = character()?;
            let says = format!("{says}{}", character.name);
            let parts = vec![
                text(lead, 96., false, 0.),
                pictures(vec![character], 420., 160., 24.),
            ];
            card(parts, says)
        };
        let of = |kind: CharacterType| -> Vec<&str> {
            let players = game.players.iter();
            let players = players.filter(|p| p.character.category == kind);
            // The Lunatic only thinks they are the Demon.
            let truly = players.filter(|p| {
                turn::character(game, &p.true_character).is_none_or(|c| c.category == kind)
            });
            truly.map(|p| p.name.as_str()).collect()
        };
        match self.kind {
            Kind::ThisPlayer => one("This player is the", "a player as the "),
            Kind::ChoseYou => one("Chosen by the", "a choice by the "),
            Kind::YouAre => one("You are the", "their character, the "),
            Kind::YourSide => {
                let side = if self.yes { "evil" } else { "good" };
                let parts = vec![text("You are", 120., false, 0.), text(side, 360., true, 0.)];
                card(parts, format!("that they are {side}"))
            }
            Kind::Number => {
                let parts = vec![text(self.number, 560., true, 0.)];
                card(parts, self.number.to_string())
            }
            Kind::YesNo => {
                let (says, notes) = if self.yes {
                    ("Yes", "yes")
                } else {
                    ("No", "no")
                };
                card(vec![text(says, 500., true, 0.)], notes.into())
            }
            Kind::TheDemon => {
                let demons = of(CharacterType::Demon);
                let (lead, says) = match demons.as_slice() {
                    [] => return None,
                    [_] => ("The Demon is", "the Demon, "),
                    _ => ("The Demons are", "the Demons, "),
                };
                let demons = list(&demons);
                let says = says.to_string() + &demons;
                let parts = vec![text(lead, 110., false, 0.), text(demons, 280., true, 0.)];
                card(parts, says)
            }
            Kind::YourMinions => {
                let minions = of(CharacterType::Minion);
                let (lead, says) = match minions.as_slice() {
                    [] => return None,
                    [_] => ("Your Minion is", "their Minion, "),
                    _ => ("Your Minions are", "their Minions, "),
                };
                let minions = list(&minions);
                let says = says.to_string() + &minions;
                let parts = vec![text(lead, 110., false, 0.), text(minions, 240., true, 0.)];
                card(parts, says)
            }
            Kind::NotInPlay => {
                if game.demon_bluffs.is_empty() {
                    return None;
                }
                let bluffs: Vec<CharacterOut> = game.demon_bluffs.clone();
                let names: Vec<&str> = bluffs.iter().map(|b| b.name.as_str()).collect();
                let says = format!("that {} are not in play", list(&names));
                let parts = vec![
                    text("These characters are not in play", 72., false, 0.),
                    pictures(bluffs, 260., 72., 36.),
                ];
                card(parts, says)
            }
            Kind::UseAbility => {
                let parts = vec![
                    text("Do you want to use", 110., false, 0.),
                    text("your ability?", 200., true, 0.),
                ];
                card(parts, "a question about their ability".into())
            }
        }
    }

    /// Why there is no card yet.
    fn missing(&self) -> &'static str {
        match self.kind {
            Kind::TheDemon => "There is no Demon.",
            Kind::YourMinions => "There are no Minions.",
            Kind::NotInPlay => "No bluffs are chosen yet.",
            _ => "Choose a character below.",
        }
    }
}

impl App {
    pub(super) fn render_compose(
        &mut self,
        game: &GameStateBase,
        compose: &Compose,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let Some(player) = game.players.iter().find(|p| p.id == compose.to) else {
            return div();
        };
        const PART: f32 = 786. / WIDTH;
        let card = compose.card(game);
        let preview = match &card {
            Some((face, _)) => self.render_face(face, PART, window, cx),
            None => div()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .child(line(compose.missing(), 28., MUTED)),
        };
        let below = self.render_values(game, compose, window, cx);
        let left = div()
            .pt(u(10.))
            .child(
                div()
                    .ml(u(57.))
                    .w(u(788.))
                    .h(u(558.))
                    .overflow_hidden()
                    .border_1()
                    .border_color(rgb(0x7a2a24))
                    .child(preview),
            )
            .child(below);

        let role = polish(&player.true_character);
        let name = headline(player.name.clone(), fit(&player.name, 92., SIDE, window));
        let kinds = Kind::ALL.map(|kind| {
            let on = compose.kind == kind;
            let color = if on { GOLD } else { TEXT };
            let size = fit_label(kind.name(), 19., 184., window);
            self.option(
                Act::Compose(Compose {
                    kind,
                    ..compose.clone()
                }),
                on,
            )
            .w(u(197.))
            .h(u(60.))
            .child(label(kind.name(), size, color))
        });
        let right = div()
            .flex_1()
            .pt(u(20.))
            .pl(u(20.))
            .pr(u(32.))
            .pb(u(24.))
            .flex()
            .flex_col()
            .child(name)
            .child(line(role, 24., MUTED))
            .child(prose("This is what they will see.", 26., BRIGHT).mt(u(20.)))
            .child(div().flex_1())
            .child(label("Card", 18., MUTED).mb(u(10.)))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(u(10.))
                    .children(in_rows(2, kinds.into()).into_iter().map(|r| r.gap(u(10.)))),
            );

        self.mean(format!("compose {}", compose.to), cx);
        let back = self.button(Act::Sheet(compose.to));
        let back = back.w(u(112.)).h(u(92.)).mx(u(20.));
        let main = if card.is_some() {
            self.main_button(Act::Main, "Show the card", String::new(), true, 30.)
        } else {
            self.idle_button("Show the card").flex_1()
        };
        let buttons = div()
            .h(u(124.))
            .flex()
            .child(back.child(line("Back", 21., TEXT)))
            .child(main);
        let night = format!("Night {}", game.day_number + 1);
        let top = div().h(u(72.)).pl(u(26.)).flex().items_center();
        let top = top
            .child(title(night, 52.))
            .child(label("A card of your own", 20., MUTED).ml(u(18.)));
        frame(top, left, right, buttons)
    }

    /// What goes on the card.
    fn render_values(
        &mut self,
        game: &GameStateBase,
        compose: &Compose,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Div {
        if compose.kind.names() {
            let all = turn::characters(game, Edit::Character);
            // Three lines, whatever the script.
            let across = all.len().div_ceil(3).max(8);
            let cell = Cell {
                width: 864. / across as f32,
                height: 88.,
                icon: 42.,
                text: 16.,
            };
            let cells: Vec<Div> = all
                .iter()
                .map(|character| {
                    let on = compose.character.as_ref() == Some(&character.name);
                    let act = Act::Compose(Compose {
                        character: Some(character.name.clone()),
                        ..compose.clone()
                    });
                    self.character_cell(character, act, on, cell, window, cx)
                })
                .collect();
            return div()
                .mt(u(18.))
                .ml(u(18.))
                .w(u(866.))
                .flex()
                .flex_col()
                .gap(u(4.))
                .children(
                    in_rows(across, cells)
                        .into_iter()
                        .map(|r| r.justify_center()),
                );
        }
        let with = |change: &dyn Fn(&mut Compose)| {
            let mut new = compose.clone();
            change(&mut new);
            new
        };
        let values: Vec<(String, Compose)> = match compose.kind {
            Kind::Number => (0..=6)
                .map(|n| (n.to_string(), with(&|c| c.number = n)))
                .collect(),
            Kind::YesNo => vec![
                ("No".into(), with(&|c| c.yes = false)),
                ("Yes".into(), with(&|c| c.yes = true)),
            ],
            Kind::YourSide => vec![
                ("Good".into(), with(&|c| c.yes = false)),
                ("Evil".into(), with(&|c| c.yes = true)),
            ],
            _ => Vec::new(),
        };
        let values = values.into_iter().map(|(text, new)| {
            let on = new == *compose;
            let color = if on { GOLD } else { 0xc9aeab };
            self.button(Act::Compose(new)).flex_1().h(u(128.)).child(
                line(text, 58., color).relative().children(on.then(|| {
                    let ring = marks::ring(GOLD).absolute();
                    ring.left(u(-26.)).right(u(-26.)).top(u(-4.)).h(u(84.))
                })),
            )
        });
        div()
            .mt(u(34.))
            .ml(u(57.))
            .w(u(788.))
            .flex()
            .gap(u(12.))
            .children(values)
    }
}
