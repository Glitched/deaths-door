//! A nomination: who nominates whom, whose hands are up, and what it came to.

use std::f32::consts::{PI, TAU};

use deaths_door::game_state::{JudgeRuling, NominationOutcome};
use deaths_door::routes::game::GameStateBase;
use gpui::{Context, Div, Window, div, prelude::*};

use super::circle::{Layout, Seat};
use super::motion::{COUNT, LIGHT};
use super::theme::{
    BRIGHT, MUTED, SIDE, TEXT, WARNING, WHITE, balanced, blood, fit, label, line, prose, u,
};
use super::today::{self, Count, Page, Today, View};
use super::{Act, App};

/// Enough votes.
const REACHED: u32 = 0xff2f24;

impl App {
    fn today(&self) -> Today {
        self.game().expect("it is being shown").today.clone()
    }

    pub(super) fn render_nominate(
        &mut self,
        game: &GameStateBase,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let today = self.today();
        let players = today::players_nominate(game) && !today.exile;
        let choosing_by = players && today.by.is_none();
        let mut seats = self.town(game);
        for seat in &mut seats {
            let name = &seat.name;
            let nominating = today.by.as_ref() == Some(name);
            let can = if choosing_by {
                game.eligible_nominators.contains(name)
            } else {
                today::can_be_nominated(game, &today, name)
            };
            if !seat.dead && !can && !today.exile {
                seat.note = if choosing_by {
                    "Has nominated"
                } else {
                    "Was nominated"
                }
                .into();
            }
            seat.dim = !can;
            seat.lit = nominating;
            if nominating {
                seat.note = "Nominating".into();
            }
            if today.who.as_ref() == Some(name) {
                seat.nominated = true;
                seat.chosen = true;
                seat.note = if nominating {
                    "Nominates self"
                } else {
                    "Nominated"
                }
                .into();
            }
            if !can {
                seat.act = None;
            }
        }
        let strikes = match (&today.by, &today.who) {
            (Some(by), Some(who)) => today::virgin_strikes(game, by, who),
            _ => false,
        };
        let cursed = today.by.as_ref().filter(|_| today.who.is_some());
        let cursed = cursed.is_some_and(|by| today::witch_strikes(game, by));
        let title = today.who.clone().or(today.by.clone());
        let title = title.unwrap_or_else(|| "Who?".into());
        let sub = nominated_by(&today);
        let prompt = match (&today.by, &today.who) {
            (_, Some(_)) if strikes => "No vote",
            (_, Some(_)) => "Ready to vote",
            (Some(_), None) => "Who do they nominate?",
            _ => "",
        };
        let middle = vec![line(prompt, 28., TEXT).mt(u(10.))];
        let layout = self.stage(seats.len());
        let left = self.count_circle(layout, seats, (title, sub), middle, None, window);

        let (head, say) = match (&today.by, &today.who) {
            (_, Some(who)) if today.exile => (
                format!("Exile {who}?"),
                "Everyone may support it, dead or alive. No dead votes are spent.".into(),
            ),
            (None, None) if today.exile => (
                "A call for exile".into(),
                "Tap the traveler to exile.".into(),
            ),
            (None, None) if !players => (
                "New nomination".into(),
                "The Storyteller nominates today. Tap who you nominate.".into(),
            ),
            (None, None) => (
                "New nomination".into(),
                "Tap the player who is nominating.".into(),
            ),
            (Some(by), None) => (
                format!("{by} nominates someone"),
                "Tap the player they nominate.".into(),
            ),
            (Some(by), Some(who)) if strikes => (
                format!("{by} nominates {who}"),
                format!("{by} dies for nominating {who}. There is no vote."),
            ),
            (Some(by), Some(who)) if cursed => (
                format!("{by} nominates {who}"),
                format!("{by} dies for nominating. The vote on {who} still goes ahead."),
            ),
            (by, Some(who)) => {
                let first = today::order(game, &today).into_iter().next();
                let first = first.unwrap_or_default();
                let head = match by {
                    Some(by) if by == who => format!("{by} nominates themself"),
                    Some(by) => format!("{by} nominates {who}"),
                    None => format!("You nominate {who}"),
                };
                (
                    head,
                    format!("The count starts with {first} and goes clockwise."),
                )
            }
        };
        let exile = (today.who.is_none() && today::can_exile(game)).then(|| {
            let text = if today.exile {
                "Nominate a player instead"
            } else {
                "Exile a traveler instead"
            };
            div().flex().child(
                self.button(Act::Exile)
                    .h(u(60.))
                    .px(u(20.))
                    .child(line(text, 21., TEXT)),
            )
        });
        let right = side(head, say, window)
            .children(exile)
            .child(div().flex_1())
            .children(earlier(game, None));
        let buttons = match (&today.by, &today.who) {
            (Some(by), Some(_)) if strikes => {
                let hold = Some((Act::HoldVote, "Hold the vote instead"));
                self.day_buttons(hold, format!("Execute {by}"), true, window, cx)
            }
            (Some(by), Some(_)) if cursed => {
                let spare = Some((Act::HoldVote, "Vote, but nobody dies"));
                self.day_buttons(spare, format!("{by} dies, then vote"), true, window, cx)
            }
            (_, Some(_)) => self.day_buttons(None, "Start the vote".into(), true, window, cx),
            _ => {
                self.mean("choosing".into(), cx);
                self.idle_button("Choose a player")
            }
        };
        let back = if today.missed {
            (Act::View(View::Sundown), "Sundown")
        } else {
            (Act::View(View::Town), "Day")
        };
        let back = vec![self.small_button(back.0, back.1)];
        let day = format!("Day {}", game.day_number);
        self.frame(
            self.day_top(day, standing(game), back),
            left,
            right,
            buttons,
        )
    }

    /// Hands go up by tapping names, in whatever order they are seen.
    pub(super) fn render_count(
        &mut self,
        game: &GameStateBase,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let today = self.today();
        let count = Count::new(game, &today);
        let who = today.who.clone().unwrap_or_default();
        let order = today::order(game, &today);
        let mut seats = self.town(game);
        for seat in &mut seats {
            seat.hand = today.voters.contains(&seat.name);
            if seat.name == who {
                seat.nominated = true;
                seat.note = "Nominated".into();
            }
            if !order.contains(&seat.name) {
                seat.act = None;
                seat.barred = true;
            }
        }
        let layout = self.stage(seats.len());
        let title = (who.clone(), nominated_by(&today));
        let part = reached(count.votes, count.needed);
        let middle = self.tally(count.votes, count.needed);
        let left = self.count_circle(layout, seats, title, middle, part, window);

        // The town is watching, so not whose hand it is.
        let shown = self.peeking();
        let warning = count.butler.as_ref().map(|(butler, master)| {
            let text = match shown {
                true => format!("{butler} may only vote if {master} votes."),
                false => "One of these hands shouldn’t be up.".into(),
            };
            let toggle = if shown { "Hide" } else { "Show whose" };
            div()
                .flex()
                .items_center()
                .gap(u(16.))
                .child(prose(text, 23., WARNING).flex_1().min_w_0())
                .child(self.small_button(Act::Peek, toggle))
        });
        let judge = (game.judge_available && !today.exile).then(|| {
            let rule = |ruling, text: &'static str| {
                self.button(Act::Judge(ruling))
                    .h(u(60.))
                    .px(u(18.))
                    .child(label(text, 20., TEXT))
            };
            div()
                .child(label("Or the Judge decides", 20., MUTED))
                .child(
                    div()
                        .mt(u(8.))
                        .flex()
                        .gap(u(10.))
                        .child(rule(JudgeRuling::Pass, "It passes"))
                        .child(rule(JudgeRuling::Fail, "It fails")),
                )
        });
        let right = side("Tap everyone with a hand up".into(), count.status, window)
            .children(warning)
            .children(judge)
            .child(div().flex_1())
            .children(earlier(game, None));
        let buttons = self.day_buttons(None, count.button, true, window, cx);
        let cancel = vec![self.small_button(Act::CancelVote, "Cancel vote")];
        let day = format!("Day {}", game.day_number);
        self.frame(
            self.day_top(day, standing(game), cancel),
            left,
            right,
            buttons,
        )
    }

    /// The vote as it was recorded.
    pub(super) fn render_counted(
        &mut self,
        game: &GameStateBase,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let today = self.today();
        let last = match (today.exile, game.exiles_today.last()) {
            (true, Some(exile)) => Some(Recorded {
                who: exile.player_name.clone(),
                by: None,
                voters: exile.supporters.clone(),
                votes: exile.votes,
                needed: game.exile_threshold as u32,
                outcome: if exile.exiled {
                    NominationOutcome::Exiled
                } else {
                    NominationOutcome::ExileFailed
                },
            }),
            _ => game.nominations_today.last().map(|n| Recorded {
                who: n.player_name.clone(),
                by: n.nominator.clone(),
                voters: n.voters.clone(),
                votes: n.votes,
                needed: today::was_needed(game, n),
                outcome: n.outcome,
            }),
        };
        let mut seats = self.town(game);
        let layout = self.stage(seats.len());
        let (left, right) = match last {
            // It was taken back on another device.
            None => (
                self.count_circle(
                    layout,
                    seats,
                    ("Day".into(), String::new()),
                    Vec::new(),
                    None,
                    window,
                ),
                side("No votes yet".into(), String::new(), window),
            ),
            Some(vote) => {
                for seat in &mut seats {
                    let up = vote.voters.contains(&seat.name);
                    seat.hand = up;
                    seat.dim = !up;
                    if seat.name == vote.who {
                        seat.nominated = true;
                        seat.note = "Nominated".into();
                    }
                }
                let by = vote.by.map(|by| format!("Nominated by {by}"));
                let title = (vote.who.clone(), by.unwrap_or_default());
                let middle = self.tally(vote.votes, vote.needed);
                let part = reached(vote.votes, vote.needed);
                let left = self.count_circle(layout, seats, title, middle, part, window);
                let (who, got) = (&vote.who, today::votes(vote.votes));
                let next = match today::can_nominate(game) {
                    true => format!("The next nominee needs {}.", game.votes_to_take_block),
                    false => String::new(),
                };
                let forced = vote.outcome == NominationOutcome::OnTheBlock;
                let got = match forced && vote.votes < vote.needed {
                    true => format!("{got}, but the Judge had it pass"),
                    false => got,
                };
                let block = game.chopping_block.as_ref();
                let (head, say) = match vote.outcome {
                    NominationOutcome::OnTheBlock => {
                        (format!("{who} is on the block"), format!("{got}. {next}"))
                    }
                    NominationOutcome::TieBlockEmptied => (
                        "Nobody is on the block".into(),
                        format!("{got}, which is a tie. {next}"),
                    ),
                    NominationOutcome::BlockUnchanged => (
                        format!("Not enough votes for {who}"),
                        match block {
                            Some(block) => {
                                format!("{got}. {} stays on the block. {next}", block.player_name)
                            }
                            None => format!("{got}. {next}"),
                        },
                    ),
                    NominationOutcome::Exiled => (format!("{who} is exiled"), format!("{got}.")),
                    NominationOutcome::ExileFailed => (format!("{who} stays"), format!("{got}.")),
                };
                let right = side(head, say, window).child(div().flex_1());
                let but = (!today.exile).then_some(who.as_str());
                (left, right.children(earlier(game, but)))
            }
        };
        let buttons = match self.ending_buttons(game, Page::Counted, window, cx) {
            Some(buttons) => buttons,
            None if today::can_nominate(game) => self.day_buttons(
                Some((Act::View(View::Sundown), "End the day")),
                "New nomination".into(),
                true,
                window,
                cx,
            ),
            None => self.day_buttons(None, "End the day".into(), true, window, cx),
        };
        let back = vec![self.small_button(Act::View(View::Town), "Day")];
        let day = format!("Day {}", game.day_number);
        self.frame(
            self.day_top(day, standing(game), back),
            left,
            right,
            buttons,
        )
    }

    /// The number in the middle.
    pub(super) fn tally(&self, votes: u32, needed: u32) -> Vec<Div> {
        let color = if votes >= needed { REACHED } else { BRIGHT };
        let number = line(votes.to_string(), 150., color).line_height(u(156.));
        vec![
            self.motion.count("votes", votes as f32, number),
            line(format!("of {needed} needed"), 24., TEXT),
        ]
    }

    /// The circle round a nominee, `part` of it drawn from the top.
    pub(super) fn count_circle(
        &self,
        layout: Layout,
        seats: Vec<Seat>,
        (title, sub): (String, String),
        middle: Vec<Div>,
        part: Option<f32>,
        window: &Window,
    ) -> Div {
        let oval = layout.count();
        let [x, y] = oval.centre;
        let size = fit(&title, 76., 330., window);
        let light = self.motion.enter("title", &title, LIGHT);
        div()
            .children(part.map(|part| {
                let part = self.motion.follow("reached", "", part.min(1.), COUNT);
                let turn = TAU * part.min(1.);
                oval.draw(-PI / 2., turn).absolute().inset_0()
            }))
            .child(
                div()
                    .absolute()
                    .left(u(x - 200.))
                    .top(u(y - 188.))
                    .w(u(400.))
                    .h(u(376.))
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .child(
                        div()
                            .h(u(88.))
                            .flex()
                            .items_center()
                            .child(blood(title, size).opacity(light)),
                    )
                    .child(label(sub, 20., MUTED))
                    .children(middle),
            )
            .child(self.circle(layout, seats, window))
    }
}

/// A vote that is over.
struct Recorded {
    who: String,
    by: Option<String>,
    voters: Vec<String>,
    votes: u32,
    needed: u32,
    outcome: NominationOutcome,
}

fn nominated_by(today: &Today) -> String {
    match (&today.by, &today.who) {
        (Some(by), Some(who)) if by == who => "Nominated by themself".into(),
        (Some(by), Some(_)) => format!("Nominated by {by}"),
        (Some(_), None) => "Is nominating".into(),
        (None, Some(_)) if today.exile => "A call for exile".into(),
        (None, Some(_)) => "Nominated by you".into(),
        (None, None) => String::new(),
    }
}

/// How much of the ring to draw.
fn reached(votes: u32, needed: u32) -> Option<f32> {
    Some(votes as f32 / needed.max(1) as f32)
}

/// The right side, with a line on what is happening and one on what to do.
pub(super) fn side(head: String, say: String, window: &Window) -> Div {
    div()
        .flex_1()
        .pt(u(34.))
        .pl(u(20.))
        .pr(u(32.))
        .pb(u(20.))
        .flex()
        .flex_col()
        .gap(u(22.))
        .child(
            div()
                .child(balanced(head, 48., WHITE, SIDE, window).line_height(u(54.)))
                .child(balanced(say, 23., 0xd3b9b6, SIDE, window).mt(u(14.))),
        )
}

/// Who is on the block, or what it takes to get there.
fn standing(game: &GameStateBase) -> String {
    let alive = game.living_player_count;
    let needed = today::votes(game.votes_to_take_block);
    match (&game.chopping_block, game.tied_votes) {
        (Some(block), _) => {
            let with = block.votes.map(|v| format!(" with {v}"));
            let with = with.unwrap_or_default();
            format!(
                "{alive} alive. {} is on the block{with}.",
                block.player_name
            )
        }
        (None, Some(_)) => format!("{alive} alive. It takes {needed} after the tie."),
        (None, None) => format!("{alive} alive. It takes {needed}."),
    }
}

/// Today's other nominations, the latest four, without that of `but`.
fn earlier(game: &GameStateBase, but: Option<&str>) -> Option<Div> {
    let nominations = game.nominations_today.iter();
    let others: Vec<_> = nominations
        .filter(|n| Some(n.player_name.as_str()) != but)
        .collect();
    let skip = others.len().saturating_sub(4);
    let rows = others.iter().skip(skip).map(|nomination| {
        div()
            .h(u(38.))
            .flex()
            .items_center()
            .child(div().w(u(150.)).pr(u(10.)).overflow_hidden().child(line(
                nomination.player_name.clone(),
                24.,
                TEXT,
            )))
            .child(label(today::votes(nomination.votes), 20., TEXT).w(u(82.)))
            .child(label(today::standing_note(game, nomination), 18., MUTED))
    });
    (!others.is_empty()).then(|| {
        div()
            .flex_none()
            .child(label("Earlier today", 18., MUTED).mb(u(6.)))
            .children(rows)
    })
}
