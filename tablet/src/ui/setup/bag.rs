//! Step 3: which characters go in the bag.

use deaths_door::character::Character;
use deaths_door::character_type::CharacterType;
use deaths_door::routes::game::GameStateResponse;
use gpui::{Context, Div, Window, div, img, prelude::*, rgb};

use super::super::icons::{Scale, Tone};
use super::super::motion::LIGHT;
use super::super::plan::{TYPES, needs_bluffs, type_name};
use super::super::theme::{
    self, EVIL, FAINT, GOLD, MUTED, SIDE, TEXT, WARNING, WHITE, balanced, fit, fit_label, in_rows,
    label, line, prose, title, u,
};
use super::super::{Act, App, marks};
use super::Do;

/// The width all characters share.
const ROOM: f32 = 882.;

fn is_evil(character: &Character) -> bool {
    matches!(
        character.category,
        CharacterType::Minion | CharacterType::Demon
    )
}

impl App {
    pub(super) fn render_bag(
        &mut self,
        state: &GameStateResponse,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let plan = self.setup().plan.clone();
        let (cast, players, bag) = (plan.cast(), plan.players(), plan.bag());
        let (have, need) = (bag.have(cast), bag.need(cast, players));
        let missing = bag.missing(cast, players);
        let full = have == need;

        let free = bag.free(cast);
        let bluffs = needs_bluffs(players);
        // Known before the bag is full, so that nothing moves when it is.
        let good = [CharacterType::Townsfolk, CharacterType::Outsider];
        let good = good.iter().flat_map(|kind| of(cast, *kind));
        let good = good.filter(|c| c.is_dealt()).count();
        let left_over = good.saturating_sub(need[0] + need[1]);
        let rows = if bluffs { left_over.div_ceil(8) } else { 1 };
        // Two rows of bluffs, in small games, need the air between the groups.
        let gap = if rows > 1 { 20. } else { 38. };

        let evil = TYPES[2..].iter().map(|kind| of(cast, *kind).len());
        let evil_cell = (ROOM / evil.sum::<usize>() as f32).min(126.);
        let mut groups = Vec::new();
        for (kind, category) in TYPES.into_iter().enumerate() {
            let characters = of(cast, category);
            let cell = if kind > 1 { evil_cell } else { 126. };
            let width = match kind {
                0 => ROOM,
                _ => cell * characters.len() as f32,
            };
            let off = have[kind] != need[kind];
            let mut count = format!("{} of {}", have[kind], need[kind]);
            if off {
                let by = have[kind].abs_diff(need[kind]);
                let what = if have[kind] < need[kind] {
                    "add"
                } else {
                    "remove"
                };
                count += &format!(", {what} {by}");
            }
            let several = if kind == 3 { need[3] } else { 2 };
            let drawn = self
                .motion
                .draw("strokes", kind.to_string(), have[kind] as f32);
            let heading = heading(
                type_name(kind, several),
                kind > 1,
                count,
                off,
                drawn,
                need[kind],
            );
            let characters = characters.into_iter().map(|character| {
                let on = bag.characters.contains(&character.name);
                let act = Do::Put(character.name.clone());
                self.character(character, act, on, false, cell, window, cx)
            });
            let characters: Vec<Div> = characters.collect();
            groups.push(
                div().w(u(width)).flex_none().child(heading).child(
                    div()
                        .mt(u(10.))
                        .flex()
                        .flex_col()
                        .gap(u(12.))
                        .children(in_rows((width / cell).round() as usize, characters)),
                ),
            );
            if kind == 1 {
                let slot = bag.unaware(cast).into_iter().next().map(|who| {
                    let believed = bag.believes.get(&who.name);
                    let believed = believed.and_then(|b| cast.iter().find(|c| c.name == *b));
                    self.belief(who, believed, window, cx)
                });
                groups.push(div().w(u(ROOM - width)).pt(u(40.)).pl(u(8.)).children(slot));
            }
        }

        let bluffing = if !bluffs {
            div().child(note("With fewer than 7 players, the Demon isn’t told any."))
        } else if !full {
            div().child(note(
                "Finish the bag, then choose three good characters who are not in it.",
            ))
        } else {
            let cell = if left_over > 7 { 110. } else { 126. };
            let free: Vec<Div> = free
                .into_iter()
                .map(|character| {
                    let on = bag.bluffs.contains(&character.name);
                    let act = Do::Bluff(character.name.clone());
                    self.character(character, act, on, false, cell, window, cx)
                })
                .collect();
            div()
                .mt(u(10.))
                .flex()
                .flex_col()
                .gap(u(6.))
                .children(in_rows((ROOM / cell) as usize, free))
        };
        let count = if bluffs {
            format!("{} of 3", bag.bluffs.len())
        } else {
            String::new()
        };
        let short = full && bluffs && bag.bluffs.len() < 3;
        let (chosen, wanted) = if bluffs {
            (bag.bluffs.len(), 3)
        } else {
            (0, 0)
        };
        let bluffing = div()
            .mt(u(if rows > 1 { 14. } else { 36. }))
            .child(
                div()
                    .h(u(1.))
                    .ml(u(12.))
                    .mr(u(24.))
                    .mb(u(if rows > 1 { 10. } else { 18. }))
                    .bg(rgb(FAINT)),
            )
            .child(heading(
                "Bluffs for the Demon",
                false,
                count,
                short,
                self.motion.draw("strokes", "bluffs", chosen as f32),
                wanted,
            ))
            .child(bluffing);
        let townsfolk = groups.remove(0);
        let left = div()
            .pt(u(if rows > 1 { 4. } else { 14. }))
            .pl(u(14.))
            .child(
                div()
                    .w(u(ROOM))
                    .flex()
                    .flex_col()
                    .gap(u(gap))
                    .child(townsfolk)
                    .children(in_rows(2, groups)),
            )
            .child(bluffing);

        let deceiving = self.setup().deceiving.clone();
        let right = div()
            .pt(u(4.))
            .pl(u(20.))
            .pr(u(32.))
            .pb(u(16.))
            .child(title("Fill the bag", 80.));
        let right = match deceiving {
            Some(who) => {
                let beliefs = bag.beliefs(cast, &who);
                let now = bag.believes.get(&who);
                let beliefs = beliefs.into_iter().map(|character| {
                    let on = Some(&character.name) == now;
                    let act = Do::Believe(character.name.clone());
                    self.character(character, act, on, true, 140., window, cx)
                });
                let beliefs: Vec<Div> = beliefs.collect();
                let ask = format!("Who does the {who} think they are?");
                right
                    .child(balanced(ask, 28., WHITE, SIDE, window).mt(u(4.)).mb(u(14.)))
                    .child(
                        div()
                            .mx(u(-10.))
                            .flex()
                            .flex_col()
                            .gap(u(4.))
                            .children(in_rows(3, beliefs)),
                    )
                    .child(
                        self.button(Act::Setup(Do::CloseBeliefs))
                            .mt(u(20.))
                            .h(u(56.))
                            .child(line("Close", 21., TEXT)),
                    )
            }
            None => {
                let total = bag.characters.len();
                let say = match full {
                    true => vec!["The bag is full".to_string()],
                    false => bag.all_off(cast, players),
                };
                let size = if say.len() > 2 { 28. } else { 32. };
                let say = say.into_iter().map(|part| line(part, size, WHITE));
                let color = if full { WHITE } else { theme::RED };
                let short = (0..4).any(|kind| have[kind] < need[kind]);
                let fill = short || (full && missing.is_some());
                let fill = fill.then(|| {
                    self.button(Act::Setup(Do::Fill))
                        .w_full()
                        .h(u(76.))
                        .child(line("Fill the rest at random", 23., WHITE))
                });
                let empty = (total > 0).then(|| {
                    self.button(Act::Setup(Do::Empty))
                        .h(u(60.))
                        .px(u(20.))
                        .child(line("Empty the bag", 21., TEXT))
                });
                let notes = bag.notes(cast).into_iter();
                right
                    .child(
                        div()
                            .h(u(164.))
                            .flex()
                            .items_end()
                            .gap(u(16.))
                            .child(self.motion.count(
                                "bag",
                                total as f32,
                                line(total.to_string(), 158., color).line_height(u(164.)),
                            ))
                            .child(line(format!("of {players}"), 32., TEXT).mb(u(22.))),
                    )
                    .child(div().mt(u(4.)).children(say))
                    .children(
                        notes.map(|note| balanced(note, 23., 0xd3b9b6, SIDE, window).mt(u(14.))),
                    )
                    .child(
                        div()
                            .mt(u(28.))
                            .flex()
                            .flex_col()
                            .items_start()
                            .gap(u(12.))
                            .children(fill)
                            .children(empty),
                    )
            }
        };

        let dealt = plan.still_dealt(Some(state.base.game_id));
        self.mean(format!("setup bag {dealt} {}", missing.is_none()), cx);
        let buttons = match missing {
            Some(missing) => {
                let why = label(missing, 18., 0xc9aeab);
                self.idle_button("Seat the players").child(why)
            }
            None => {
                let (text, note) = if dealt {
                    ("Back to the seats", "Everyone keeps their character")
                } else {
                    ("Seat the players", "Deals one character to each")
                };
                let main = self.main_button(Act::Main, text, note.into(), true, 30.);
                div().flex().child(main)
            }
        };
        let screen = self.frame(self.setup_top(state, None), left, right, buttons);
        div()
            .size_full()
            .relative()
            .child(screen)
            .children(self.render_lost())
            .children(self.render_about(window, cx))
    }

    /// One to choose: an icon and a name. Holding it shows its rule.
    #[allow(clippy::too_many_arguments)]
    fn character(
        &mut self,
        character: &Character,
        act: Do,
        on: bool,
        bright: bool,
        width: f32,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let evil = is_evil(character);
        let tone = if evil { Tone::Evil } else { Tone::Good };
        let icon = self.icon(&character.get_icon_path(), tone, Scale::Seat, cx);
        let act = Act::Setup(act);
        let color = match (on || self.pressed(&act), bright, evil) {
            (true, ..) => GOLD,
            (_, true, _) => 0xe3cbc8,
            (_, _, true) => 0xc4665e,
            _ => 0xa08783,
        };
        let least = match (bright, evil) {
            (true, _) => 1.,
            (_, true) => 0.35,
            _ => 0.6,
        };
        let key = format!("{act:?}");
        let light = self.motion.fade("bag", &key, on, LIGHT);
        let shown = least + (1. - least) * light;
        let name = super::super::turn::polish(&character.name);
        let size = fit_label(&name, 17., width - 6., window);
        div()
            .relative()
            .w(u(width))
            .h(u(if bright { 95. } else { 100. }))
            .flex()
            .flex_none()
            .flex_col()
            .items_center()
            .child(div().relative().size(u(60.)).children(icon.map(|icon| {
                img(icon)
                    .absolute()
                    .left(u(-15.))
                    .top(u(-15.))
                    .size(u(90.))
                    .opacity(shown)
            })))
            .child(
                label(name, size, color)
                    .relative()
                    .mt(u(4.))
                    .line_height(u(28.))
                    .when(evil, |name| name.italic())
                    .children(
                        self.underline(&key, on, GOLD)
                            .map(|line| line.left(u(-4.)).right(u(-4.)).bottom(u(-5.)).h(u(9.))),
                    ),
            )
            .child(self.targets.over(act))
    }

    /// Who the Drunk thinks they are, beside the Outsiders.
    fn belief(
        &mut self,
        who: &Character,
        believed: Option<&Character>,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let icon = believed.and_then(|b| {
            let tone = if is_evil(b) { Tone::Evil } else { Tone::Good };
            self.icon(&b.get_icon_path(), tone, Scale::Seat, cx)
        });
        let icon = icon.map(|icon| {
            div()
                .relative()
                .size(u(60.))
                .flex_none()
                .child(img(icon).absolute().left(u(-15.)).top(u(-15.)).size(u(90.)))
        });
        let (name, change) = match believed {
            Some(believed) => (format!("the {}", believed.name), "Change"),
            None => ("Not chosen yet".into(), "Choose"),
        };
        let size = fit(&name, 21., 170., window);
        self.button(Act::Setup(Do::Deceive(who.name.clone())))
            .w(u(350.))
            .h(u(92.))
            .pl(u(16.))
            .pr(u(18.))
            .gap(u(14.))
            .children(icon)
            .child(
                div()
                    .flex_1()
                    .child(label(
                        format!("The {} thinks they are", who.name),
                        17.,
                        MUTED,
                    ))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(line(name, size, WHITE).line_height(u(32.)))
                            .child(label(change, 18., TEXT)),
                    ),
            )
    }

    /// The rule of the character being held, until the next tap.
    fn render_about(&mut self, window: &Window, cx: &mut Context<Self>) -> Option<Div> {
        let (name, near) = self.setup().about.clone()?;
        let character = self.setup().plan.cast().iter().find(|c| c.name == name)?;
        let close = Act::Setup(Do::CloseAbout);
        Some(self.render_rule(&character.to_out(), near, close, window, cx))
    }
}

fn of(cast: &'static [Character], kind: CharacterType) -> Vec<&'static Character> {
    cast.iter().filter(|c| c.category == kind).collect()
}

fn note(text: &'static str) -> Div {
    prose(text, 22., MUTED).mt(u(22.)).ml(u(12.))
}

/// "Townsfolk 5 of 7, add 2", with a stroke for each.
fn heading(
    name: &'static str,
    evil: bool,
    count: String,
    off: bool,
    have: f32,
    need: usize,
) -> Div {
    div()
        .h(u(30.))
        .pl(u(12.))
        .flex()
        .items_center()
        .gap(u(10.))
        .children(evil.then(|| marks::horns(EVIL).w(u(17.)).h(u(12.)).flex_none()))
        .child(line(name, 22., WHITE))
        .child(label(count, 18., if off { WARNING } else { MUTED }))
        .child(marks::strokes(have, need).ml(u(4.)).w(u(120.)).h(u(20.)))
}
