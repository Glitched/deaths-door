//! The end of the day: who is executed, and putting right a vote that was
//! counted wrong.

use deaths_door::routes::game::GameStateBase;
use gpui::{Context, Div, Window, div, prelude::*};

use super::circle::Layout;
use super::start::frame;
use super::theme::{
    BRIGHT, GOLD, MUTED, SIDE, TEXT, WARNING, WHITE, balanced, fit, label, line, prose, u,
};
use super::today::{self, Choice, View, votes};
use super::vote::side;
use super::{Act, App};

impl App {
    pub(super) fn render_sundown(
        &mut self,
        game: &GameStateBase,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let today = self.game().expect("it is being shown").today.clone();
        let (advice, why) = today::advice(game);
        let choice = today.choice.clone().unwrap_or_else(|| advice.clone());
        let rows = game.nominations_today.len() + 1;
        let height = match rows {
            ..=6 => 88.,
            7 => 74.,
            _ => 64.,
        };
        let row = |to: Choice, name: String, note: String, count: Option<u32>| {
            let on = choice == to;
            let (color, note_color) = if on { (GOLD, 0xe3c98d) } else { (WHITE, MUTED) };
            let size = fit(&name, 32., 210., window);
            let recount = count.map(|count| {
                self.button(Act::Recount(name.clone()))
                    .w(u(150.))
                    .h_full()
                    .gap(u(6.))
                    .child(line(count.to_string(), 32., WHITE))
                    .child(label(if count == 1 { "vote" } else { "votes" }, 20., TEXT))
            });
            div()
                .flex_none()
                .h(u(height))
                .flex()
                .gap(u(10.))
                .child(
                    self.option(Act::Choose(to), on)
                        .flex_1()
                        .h_full()
                        .pl(u(24.))
                        .justify_start()
                        .child(
                            div()
                                .w(u(230.))
                                .flex_none()
                                .child(line(name.clone(), size, color)),
                        )
                        .child(label(note, 20., note_color)),
                )
                .children(recount)
        };
        let mut list: Vec<Div> = game
            .nominations_today
            .iter()
            .map(|nomination| {
                let name = nomination.player_name.clone();
                let note = today::standing_note(game, nomination).to_string();
                row(
                    Choice::Player(name.clone()),
                    name,
                    note,
                    Some(nomination.votes),
                )
            })
            .collect();
        let nobody = match (&advice, game.tied_votes) {
            (Choice::Player(_), _) => "",
            (_, Some(_)) => "A tie executes nobody",
            _ => "Nobody has enough votes",
        };
        list.push(row(Choice::Nobody, "Nobody".into(), nobody.into(), None));
        let needed = votes(game.execution_threshold as u32);
        let rule = format!(
            "{} alive, so it takes {needed}. Tap a count to change whose hands were up.",
            game.living_player_count
        );
        let missed = (today::can_nominate(game)).then(|| {
            div().mt(u(14.)).flex().child(
                self.button(Act::View(View::Nominate))
                    .h(u(60.))
                    .px(u(20.))
                    .child(line("Add a missed nomination", 21., TEXT)),
            )
        });
        let left = div()
            .pt(u(20.))
            .pl(u(26.))
            .pr(u(20.))
            .pb(u(32.))
            .flex()
            .flex_col()
            .child(line("Who is executed?", 26., WHITE))
            .child(label(rule, 20., MUTED).mt(u(2.)).mb(u(14.)))
            .child(
                div()
                    .id("nominations")
                    .flex_shrink_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .flex()
                    .flex_col()
                    .gap(u(10.))
                    .children(list),
            )
            .children(missed);

        let say = |choice: &Choice| match choice.name() {
            Some(name) => format!("Execute {name}"),
            None => "Execute nobody".into(),
        };
        let against = today.choice.as_ref().map(|chosen| {
            let instead = match chosen.name() {
                Some(name) => format!("You chose {name} instead."),
                None => "You chose nobody instead.".into(),
            };
            div()
                .flex()
                .flex_col()
                .items_start()
                .gap(u(14.))
                .child(prose(instead, 23., WARNING))
                .child(
                    self.button(Act::Choose(advice.clone()))
                        .h(u(60.))
                        .px(u(20.))
                        .child(line("Go with the votes", 21., TEXT)),
                )
        });
        let fates = choice.name().map(|_| today::fates(game));
        let fates = fates.unwrap_or_default();
        let fates = (!fates.is_empty()).then(|| {
            let options = fates.into_iter().map(|(fate, text)| {
                let on = today.fate == fate;
                self.option(Act::Fate(fate), on)
                    .h(u(60.))
                    .px(u(18.))
                    .child(line(text, 21., if on { GOLD } else { TEXT }))
            });
            div()
                .child(label("What happens to them", 18., MUTED).mb(u(8.)))
                .child(div().flex().flex_wrap().gap(u(10.)).children(options))
        });
        let right = div()
            .flex_1()
            .pt(u(20.))
            .pl(u(20.))
            .pr(u(32.))
            .pb(u(20.))
            .flex()
            .flex_col()
            .gap(u(20.))
            .child(
                div()
                    .child(label("The votes say", 18., MUTED))
                    .child(balanced(say(&advice), 48., WHITE, SIDE, window).line_height(u(54.)))
                    .child(balanced(why, 26., BRIGHT, SIDE, window).mt(u(14.))),
            )
            .children(against)
            .children(fates);
        let text = match choice.name() {
            Some(name) => format!("Execute {name}"),
            None => "End with no execution".into(),
        };
        let buttons = self.day_buttons(None, text, true, window, cx);
        let back = vec![self.small_button(Act::View(View::Town), "Day")];
        let day = format!("Day {}, sundown", game.day_number);
        let alive = format!("{} alive", game.living_player_count);
        frame(self.day_top(day, alive, back), left, right, buttons)
    }

    /// Whose hands were up in an earlier vote.
    pub(super) fn render_recount(
        &mut self,
        game: &GameStateBase,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let today = self.game().expect("it is being shown").today.clone();
        let Some((who, voters)) = &today.recount else {
            return div();
        };
        let mut nominations = game.nominations_today.iter();
        let nomination = nominations.find(|n| n.player_name == *who);
        let mut seats = self.town(game);
        for seat in &mut seats {
            let can = today::could_vote(game, &today, &seat.name);
            let up = voters.contains(&seat.name);
            seat.hand = up;
            seat.barred = !can;
            if seat.dead {
                let used = game.nominations_today.iter();
                let mut used = used.filter(|n| n.voters.contains(&seat.name));
                seat.note = match used.find(|n| n.player_name != *who) {
                    Some(other) => format!("Voted for {}", other.player_name),
                    None if can => "Dead, 1 vote".into(),
                    None => "Dead, no vote".into(),
                };
            }
            if seat.name == *who {
                seat.nominated = true;
                seat.note = "Nominated".into();
            }
            if !can {
                seat.act = None;
            }
        }
        let count = today::total(game, voters, false);
        let needed = nomination.map_or(0, |n| n.threshold);
        let by = nomination.and_then(|n| n.nominator.as_ref());
        let sub = by.map(|by| format!("Nominated by {by}"));
        let layout = Layout::stage(seats.len());
        let left = self.count_circle(
            layout,
            seats,
            (who.clone(), sub.unwrap_or_default()),
            super::vote::tally(count, needed),
            None,
            window,
        );
        let right = side(
            format!("Who voted for {who}?"),
            "Tap a name to change their hand.".into(),
            window,
        );
        let cancel = Some((Act::CancelRecount, "Cancel"));
        let buttons = self.day_buttons(cancel, "Save the vote".into(), true, window, cx);
        let day = format!("Day {}, sundown", game.day_number);
        let alive = format!("{} alive", game.living_player_count);
        frame(self.day_top(day, alive, Vec::new()), left, right, buttons)
    }
}
