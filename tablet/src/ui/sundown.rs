//! The end of the day: who is executed, and putting right a vote that was
//! counted wrong.

use deaths_door::alignment::Alignment;
use deaths_door::routes::game::GameStateBase;
use gpui::{Context, Div, Window, div, prelude::*};

use super::circle::Layout;
use super::start::frame;
use super::theme::{
    BRIGHT, GOLD, MUTED, SIDE, TEXT, WARNING, WHITE, balanced, blood, fit, label, line, prose, u,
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
        let nominated = |name: &str| {
            let mut nominations = game.nominations_today.iter();
            nominations.any(|n| n.player_name == name)
        };
        let someone = choice.name().filter(|name| !nominated(name));
        let rows = game.nominations_today.len() + 1 + usize::from(someone.is_some());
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
        if let Some(name) = someone {
            let to = Choice::Player(name.into());
            list.push(row(to, name.into(), "Not nominated".into(), None));
        }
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
        let missed = today::can_nominate(game)
            .then_some((Act::View(View::Nominate), "Add a missed nomination"));
        let others = missed.into_iter();
        let others = others.chain([(Act::SomeoneElse, "Execute someone else")]);
        let others = others.map(|(act, text)| {
            let button = self.button(act).h(u(60.)).px(u(20.));
            button.child(line(text, 21., TEXT))
        });
        let others = div().mt(u(14.)).flex().gap(u(10.)).children(others);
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
            .child(others);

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
            let fates = fates.into_iter().map(|(fate, text)| (Some(fate), text));
            let options = [(None, "What the rules say")].into_iter().chain(fates);
            let options = options.map(|(fate, text)| {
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
        let shown = self.peeking();
        let check = choice.name().map(|name| {
            let toggle = if shown { "Hide" } else { "Show" };
            let lines = today::consequences(game, name).into_iter();
            let lines = lines.map(|text| prose(text, 23., WHITE).mt(u(8.)));
            div()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(label("Only for you: what this sets off", 18., MUTED))
                        .child(self.small_button(Act::Peek, toggle)),
                )
                .when(shown, |check| check.children(lines))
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
            .children(fates)
            .children(check);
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

    /// Executing someone the votes don't say, nominated or not.
    pub(super) fn render_someone(
        &mut self,
        game: &GameStateBase,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let mut seats = self.town(game);
        for seat in &mut seats {
            if !today::can_be_executed(game, &seat.name) {
                seat.dim = true;
                seat.act = None;
            }
        }
        let layout = Layout::stage(seats.len());
        let title = ("Who?".to_string(), String::new());
        let left = self.count_circle(layout, seats, title, Vec::new(), None, window);
        let right = side(
            "Execute someone else".into(),
            "Tap the player to execute. They don’t have to be nominated.".into(),
            window,
        );
        self.mean("choosing".into(), cx);
        let buttons = self.idle_button("Choose a player");
        let back = vec![self.small_button(Act::View(View::Sundown), "Sundown")];
        let day = format!("Day {}, sundown", game.day_number);
        let alive = format!("{} alive", game.living_player_count);
        frame(self.day_top(day, alive, back), left, right, buttons)
    }

    /// Saying who has won, whatever the game looks like.
    pub(super) fn render_winner(
        &mut self,
        game: &GameStateBase,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let chosen = self.game().and_then(|game| game.today.wins);
        let teams = [Alignment::Good, Alignment::Evil].map(|team| {
            let on = chosen.as_ref() == Some(&team);
            let text = match on {
                true => line(today::wins(&team), 76., GOLD),
                false => blood(today::wins(&team), 76.),
            };
            self.option(Act::Wins(team), on)
                .h(u(220.))
                .w_full()
                .child(text)
        });
        let left = div()
            .pl(u(26.))
            .pr(u(44.))
            .flex()
            .flex_col()
            .justify_center()
            .gap(u(20.))
            .children(teams);
        let right = side(
            "Who has won?".into(),
            "This tells the town. The characters can be shown after it.".into(),
            window,
        );
        let buttons = match chosen {
            Some(team) => self.day_buttons(None, today::wins(&team).into(), true, window, cx),
            None => {
                self.mean("choosing".into(), cx);
                self.idle_button("Choose a team")
            }
        };
        let back = vec![self.small_button(Act::View(View::Town), "Day")];
        let day = format!("Day {}", game.day_number);
        frame(self.day_top(day, String::new(), back), left, right, buttons)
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
