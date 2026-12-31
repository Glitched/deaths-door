//! What a press does by day, and once the game is over.

use deaths_door::alignment::Alignment;
use deaths_door::game_state::ExecutionResult;
use deaths_door::routes::game::HistoryResponse;
use deaths_door::vote::VoteInProgress;
use gpui::ClipboardItem;

use super::super::today::{self, Choice};
use super::super::{ending, turn};
use super::*;

/// How long secrets show by day.
const PEEK: Duration = Duration::from_secs(10);
const HOUR: i64 = 60 * 60;

impl Checkpoint {
    /// What brings the server's vote back to how it was, when `open` is there
    /// now.
    pub(super) fn recount(&self, open: Option<&VoteInProgress>) -> Vec<Request> {
        let Some(who) = self.today.who.as_ref().filter(|_| self.counting) else {
            let cancel = open.map(|_| Request::new("/game/vote/cancel", json!({})));
            return cancel.into_iter().collect();
        };
        let mut requests = Vec::new();
        let same = open.filter(|vote| vote.player_name == *who && vote.nominator == self.today.by);
        if same.is_none() {
            let vote = json!({ "player_name": who, "nominator": self.today.by });
            requests.push(Request::new("/game/vote/start", vote));
        }
        let raised = &self.today.voters;
        if same.map_or(!raised.is_empty(), |vote| vote.voters != *raised) {
            let voters = json!({ "voters": raised });
            requests.push(Request::new("/game/vote/voters", voters));
        }
        requests
    }
}

impl Game {
    /// The day or night changed. `woke` when it was night until now.
    pub(super) fn new_day(&mut self, game: &GameStateBase, woke: bool) {
        // An ending that still stands was already decided about.
        let over = game.game_over.as_ref().map(|over| &over.why);
        let kept = self.today.kept_playing.take();
        let kept = kept.filter(|why| Some(why) == over);
        let timer = self.today.timer;
        self.today = Today::default();
        if game.phase == Phase::Day {
            self.today = Today::morning(Uuid::new_v4().as_u128());
            if woke {
                let back = |p: &&PlayerOut| p.is_alive && self.buried.contains(&p.id);
                let back = game.players.iter().filter(back);
                self.today.back = back.map(|p| p.name.clone()).collect();
            } else {
                self.today.view = View::Town;
            }
        }
        self.today.kept_playing = kept;
        self.today.timer = timer;
        self.peek = None;
    }

    /// Take over an open vote, unless our own changes to it are on their way.
    pub(super) fn follow_vote(&mut self) {
        let vote = self.state.as_ref().and_then(|s| s.vote_in_progress.clone());
        if let Some(vote) = vote.filter(|_| self.pending == 0 && self.aside == 0) {
            self.today.follow(&vote);
        }
    }

    /// Read how everyone's game ended.
    pub(super) fn look_back(&mut self, cx: &mut Context<App>) {
        self.copied = Copied::No;
        self.fates.clear();
        let (id, reply) = (self.id, self.session.read("/game/history"));
        cx.spawn(async move |app, cx| {
            let Ok(Ok(history)) = reply.recv().await else {
                return;
            };
            let history = match serde_json::from_str::<HistoryResponse>(&history) {
                Ok(history) => history,
                Err(error) => {
                    eprintln!("deaths-door: unreadable history: {error}");
                    return;
                }
            };
            let _ = app.update(cx, |app, cx| {
                if let Some(game) = app.game_mut().filter(|game| game.id == id) {
                    game.fates = ending::fates(&history.events);
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn copy_journal(&mut self, cx: &mut Context<App>) {
        let (id, reply) = (self.id, self.session.read("/game/journal"));
        cx.spawn(async move |app, cx| {
            let journal = reply.recv().await;
            let _ = app.update(cx, |app, cx| {
                if let Some(game) = app.game_mut().filter(|game| game.id == id) {
                    game.copied = Copied::Failed;
                    if let Ok(Ok(journal)) = journal {
                        cx.write_to_clipboard(ClipboardItem::new_string(journal));
                        game.copied = Copied::Yes;
                    }
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn show_secrets(&mut self, cx: &mut Context<App>) {
        // Replacing the last one also stops it.
        self.peek = Some(cx.spawn(async move |app, cx| {
            cx.background_executor().timer(PEEK).await;
            let _ = app.update(cx, |app, cx| {
                if let Some(game) = app.game_mut() {
                    game.peek = None;
                    game.leaf = Leaf::Nothing;
                    cx.notify();
                }
            });
        }));
    }

    /// Secrets hide ten seconds after the last touch, or on the way elsewhere.
    pub(super) fn keep_peeking(&mut self, act: &Act, cx: &mut Context<App>) {
        if self.peek.is_none() || *act == Act::Peek {
            return;
        }
        let here = self.rewind.is_some()
            || matches!(
                act,
                Act::Alive(_)
                    | Act::Evil(_)
                    | Act::Reminder(_)
                    | Act::Leaf(_)
                    | Act::Become(_)
                    | Act::DeadVote
                    | Act::Choose(_)
                    | Act::Fate(_)
                    | Act::Undo
            );
        if here {
            self.show_secrets(cx);
        } else {
            self.peek = None;
            self.leaf = Leaf::Nothing;
        }
    }

    pub(super) fn act_by_day(
        &mut self,
        state: &GameStateResponse,
        act: Act,
        now: Instant,
        cx: &mut Context<App>,
    ) {
        let game = &state.base;
        match act {
            Act::Peek if self.peek.is_some() => {
                self.peek = None;
                self.leaf = Leaf::Nothing;
            }
            Act::Peek => self.show_secrets(cx),
            Act::View(View::Nominate) => {
                self.mark();
                self.today.new_nomination();
            }
            Act::View(view) => {
                self.today.view = view;
                self.today.wins = None;
            }
            Act::Wins(winner) => self.today.wins = Some(winner),
            Act::Found(way) => self.today.way = way,
            Act::MoreWays => self.today.three_more(),
            Act::KeepPlaying if self.settled(now) => {
                self.mark();
                self.today.kept_playing = game.game_over.as_ref().map(|over| over.why.clone());
            }

            Act::TimerRun => self.run_timer(state, cx),
            Act::TimerAdd(more) => {
                let seconds = (state.timer.seconds + more).clamp(0, HOUR);
                self.today.timer = self.today.timer.max(seconds);
                self.set_timer(seconds, state.timer.is_running && seconds == 0, cx);
            }
            Act::TimerSet(seconds) => {
                self.today.timer = seconds;
                self.set_timer(seconds, false, cx);
            }

            Act::Exile => {
                self.mark();
                self.today.exile = !self.today.exile;
                self.today.by = None;
                self.today.who = None;
            }
            Act::HoldVote if self.settled(now) => self.start_vote(game, None, cx),
            Act::CancelVote => {
                self.mark();
                let cancel = Request::new("/game/vote/cancel", json!({}));
                self.send(
                    "Cancelling the vote",
                    vec![cancel],
                    Then::View(View::Nominate),
                    cx,
                );
            }
            Act::Judge(ruling) if self.settled(now) => self.confirm_vote(game, Some(ruling), cx),

            Act::Choose(choice) => {
                let (advice, _) = today::advice(game);
                self.today.choice = (choice != advice).then_some(choice);
                self.today.fate = None;
            }
            Act::SomeoneElse => self.today.view = View::Someone,
            Act::Fate(fate) => self.today.fate = fate,
            Act::Recount(name) => {
                let mut nominations = game.nominations_today.iter();
                let nomination = nominations.find(|n| n.player_name == name);
                self.today.recount = nomination.map(|n| (name, n.voters.clone()));
            }
            Act::CancelRecount => self.today.recount = None,

            Act::DeadVote => self.on_sheet(
                game,
                "Changing that",
                "/players/set_has_used_dead_vote",
                |p| {
                    let used = !p.has_used_dead_vote;
                    Some(json!({ "name": p.name, "has_used_dead_vote": used }))
                },
                cx,
            ),
            Act::Shoot => {
                if let Over::Sheet(by) = self.over {
                    self.over = Over::Shot(Shot {
                        by,
                        to: None,
                        turned: false,
                        told: false,
                    });
                }
            }
            Act::TurnShot => {
                if let Over::Shot(shot) = &mut self.over {
                    shot.turned = !shot.turned;
                }
            }

            Act::RevealAll => {
                let all = game.players.iter().map(|p| p.name.clone()).collect();
                self.reveal(all, cx);
            }
            Act::HideAll => self.reveal(Vec::new(), cx),
            Act::OtherSide => {
                let other = match game.winner {
                    Some(Alignment::Good) => Alignment::Evil,
                    _ => Alignment::Good,
                };
                let end = json!({ "winner": other, "change": true });
                self.post("Changing who won", "/game/end", end, cx);
            }
            Act::CopyJournal => self.copy_journal(cx),
            _ => {}
        }
    }

    pub(super) fn main_by_day(&mut self, state: &GameStateResponse, cx: &mut Context<App>) {
        let game = &state.base;
        if game.winner.is_some() {
            if let Some(name) = ending::next(game) {
                self.reveal_too(game, name, cx);
            }
            return;
        }
        if let Over::Shot(shot) = self.over.clone() {
            return self.finish_shot(game, &shot, cx);
        }
        let page = self.today.page(state);
        if let Some(over) = game.game_over.as_ref().filter(|_| self.ends(game, page)) {
            let end = json!({ "winner": over.winner });
            return self.post("Ending the game", "/game/end", end, cx);
        }
        match page {
            Page::Ending => {
                if let Some(winner) = self.today.wins {
                    let end = json!({ "winner": winner });
                    self.post("Ending the game", "/game/end", end, cx);
                }
            }
            Page::Someone => {}
            Page::Dawn => match game.deaths_to_announce.first() {
                Some(name) => {
                    self.mark();
                    let death = json!({ "player_name": name });
                    let tell = Request::new("/game/day/announce_death", death);
                    self.send(
                        "Announcing that",
                        vec![tell],
                        Then::Announced(name.clone()),
                        cx,
                    );
                }
                None => {
                    self.today.view = View::Town;
                    if state.timer.is_running || state.timer.seconds != self.today.timer {
                        self.set_timer(self.today.timer, state.timer.is_running, cx);
                    }
                }
            },
            Page::Town if !today::can_nominate(game) => self.today.view = View::Sundown,
            Page::Town | Page::Counted if today::can_nominate(game) => {
                self.mark();
                self.today.new_nomination();
            }
            Page::Town | Page::Counted => self.today.view = View::Sundown,
            Page::Nominate => match (&self.today.by, &self.today.who) {
                (Some(by), Some(who)) if today::virgin_strikes(game, by, who) => {
                    let (by, who) = (by.clone(), who.clone());
                    self.execute(game, Some(&by), Some(&who), cx);
                }
                (Some(by), Some(_)) if today::witch_strikes(game, by) => {
                    let by = by.clone();
                    self.start_vote(game, Some(&by), cx);
                }
                (_, Some(_)) => self.start_vote(game, None, cx),
                _ => {}
            },
            Page::Count => self.confirm_vote(game, None, cx),
            Page::Sundown => {
                let choice = self.today.choice.clone();
                let choice = choice.unwrap_or_else(|| today::advice(game).0);
                self.execute(game, choice.name(), None, cx);
            }
            Page::Recount => {
                if let Some((name, voters)) = self.today.recount.clone() {
                    self.mark();
                    self.today.recount = None;
                    let votes = json!({ "player_name": name, "voters": voters });
                    let correct = Request::new("/game/nominations/correct", votes);
                    self.send("Correcting the vote", vec![correct], Then::Nothing, cx);
                }
            }
            Page::Result => {
                self.mark();
                let mut requests = Vec::new();
                if state.timer.is_running {
                    requests.push(Request::new("/timer/stop", json!({})));
                }
                requests.push(Request::new("/game/night/begin", json!({})));
                self.send("Beginning the night", requests, Then::Nothing, cx);
            }
        }
    }

    /// What a key does on the screen of the game itself.
    pub fn key(&self, key: &str) -> Option<Act> {
        let state = self.state.as_ref()?;
        let game = &state.base;
        let day = game.phase == Phase::Day && game.winner.is_none();
        let page = day.then(|| self.today.page(state));
        let act = match (key, page) {
            ("backspace", Some(Page::Count)) => Act::Undo,
            ("space", Some(Page::Town)) => Act::TimerRun,
            ("escape", Some(Page::Nominate | Page::Counted | Page::Sundown | Page::Ending)) => {
                Act::View(View::Town)
            }
            ("escape", Some(Page::Someone)) => Act::View(View::Sundown),
            ("escape", Some(Page::Recount)) => Act::CancelRecount,
            ("enter" | "space" | "right", _) => Act::Main,
            ("left" | "backspace", None) => Act::Back,
            _ => return None,
        };
        Some(act)
    }

    /// Whether the main button ends the game on this page.
    pub fn ends(&self, game: &GameStateBase, page: Page) -> bool {
        page.settles() && self.today.ending(game).is_some()
    }

    pub(super) fn tap_by_day(
        &mut self,
        state: &GameStateResponse,
        player: &PlayerOut,
        cx: &mut Context<App>,
    ) {
        let game = &state.base;
        if game.winner.is_some() {
            return self.reveal_too(game, player.name.clone(), cx);
        }
        if let Over::Shot(shot) = &mut self.over {
            if !shot.told {
                shot.to = Some(player.id);
                shot.turned = false;
            }
            return;
        }
        let name = &player.name;
        match self.today.page(state) {
            Page::Nominate => self.nominate(game, name),
            Page::Someone => {
                if today::can_be_executed(game, name) {
                    let (advice, _) = today::advice(game);
                    let choice = Choice::Player(name.clone());
                    self.today.choice = (choice != advice).then_some(choice);
                    self.today.fate = None;
                    self.today.view = View::Sundown;
                }
            }
            Page::Ending => {}
            Page::Count => {
                if today::order(game, &self.today).contains(name) {
                    self.mark();
                    self.change_hand(name, cx);
                }
            }
            Page::Recount => {
                if !today::could_vote(game, &self.today, name) {
                    return;
                }
                if let Some((_, voters)) = &mut self.today.recount {
                    match voters.iter().position(|voter| voter == name) {
                        Some(at) => {
                            voters.remove(at);
                        }
                        None => voters.push(name.clone()),
                    }
                }
            }
            _ => {
                self.over = Over::Sheet(player.id);
                self.leaf = Leaf::Nothing;
                self.follow_story(cx);
            }
        }
    }

    /// Who nominates, then whom. A tap on either takes them back.
    fn nominate(&mut self, game: &GameStateBase, name: &String) {
        let today = &self.today;
        let players = today::players_nominate(game) && !today.exile;
        if players && today.by.is_none() {
            if game.eligible_nominators.contains(name) {
                self.mark();
                self.today.by = Some(name.clone());
            }
        } else if today.who.as_ref() == Some(name) {
            self.mark();
            self.today.who = None;
        } else if today::can_be_nominated(game, today, name) {
            self.mark();
            self.today.who = Some(name.clone());
        }
    }

    /// Open the vote. `cursed` dies for nominating, by the Witch.
    fn start_vote(&mut self, game: &GameStateBase, cursed: Option<&str>, cx: &mut Context<App>) {
        let Some(who) = self.today.who.clone() else {
            return;
        };
        self.mark();
        self.today.voters.clear();
        let vote = json!({ "player_name": who, "nominator": self.today.by });
        let mut requests = vec![Request::new("/game/vote/start", vote)];
        if let Some(name) = cursed {
            requests.extend(succeed(game, name));
            let dead = json!({ "name": name, "is_alive": false });
            requests.push(Request::new("/players/set_alive", dead));
        }
        self.send("Starting the vote", requests, Then::Nothing, cx);
    }

    /// Up if it was down, and down if it was up.
    fn change_hand(&mut self, name: &String, cx: &mut Context<App>) {
        let up = !self.today.voters.contains(name);
        self.today.voters.retain(|voter| voter != name);
        if up {
            self.today.voters.push(name.clone());
        }
        let hand = json!({ "player_name": name, "voting": up });
        let raise = Request::new("/game/vote/voter", hand);
        self.send("That hand", vec![raise], Then::Aside, cx);
    }

    fn confirm_vote(
        &mut self,
        game: &GameStateBase,
        ruling: Option<deaths_door::game_state::JudgeRuling>,
        cx: &mut Context<App>,
    ) {
        let Some(who) = self.today.who.clone() else {
            return;
        };
        self.mark();
        let vote = json!({ "voters": self.today.voters, "judge": ruling });
        let mut requests = vec![Request::new("/game/vote/confirm", vote)];
        if !self.today.exile && today::spends_virgin(game, &who) {
            requests.push(spend(&who));
        }
        let then = if self.today.missed {
            View::Sundown
        } else {
            View::Counted
        };
        self.send("Recording the vote", requests, Then::View(then), cx);
    }

    /// Execute `name`, or nobody. `virgin` is who they nominated, if that is why.
    fn execute(
        &mut self,
        game: &GameStateBase,
        name: Option<&str>,
        virgin: Option<&str>,
        cx: &mut Context<App>,
    ) {
        self.mark();
        let rules = name.map(|name| today::by_the_rules(game, name).0);
        let fate = self.today.fate.filter(|_| virgin.is_none());
        let fate = fate.or(rules).unwrap_or(ExecutionResult::Died);
        let mut requests: Vec<Request> = virgin.map(spend).into_iter().collect();
        let end = Request::new("/game/day/end", json!({}));
        match name {
            Some(name) => {
                match fate {
                    ExecutionResult::Died => {
                        requests.extend(succeed(game, name));
                        requests.extend(today::minstrel_plays(game, name).map(play_minstrel));
                    }
                    ExecutionResult::Survived if today::spends_fool(game, name) => {
                        requests.push(spend(name));
                    }
                    _ => {}
                }
                let result = match fate {
                    ExecutionResult::Died => "died",
                    ExecutionResult::Survived => "survived",
                    ExecutionResult::AppearsDead => "appears_dead",
                };
                requests.push(end.with("player", name).with("result", result));
                let dead = turn::player(game, name).is_some_and(|p| !p.is_alive);
                self.today.was_dead = dead;
            }
            None => requests.push(end.with("nobody", "true")),
        }
        self.send("Ending the day", requests, Then::View(View::Town), cx);
    }

    fn finish_shot(&mut self, game: &GameStateBase, shot: &Shot, cx: &mut Context<App>) {
        let named = |id| game.players.iter().find(|p| p.id == id);
        let (Some(by), Some(to)) = (named(shot.by), shot.to.and_then(named)) else {
            return;
        };
        if shot.told {
            self.over = Over::Nothing;
            if let Some(over) = game.game_over.as_ref()
                && self.today.ending(game).is_some()
            {
                let end = json!({ "winner": over.winner });
                self.post("Ending the game", "/game/end", end, cx);
            }
            return;
        }
        let spent = today::is_slayer(game, &by.name).then(|| spend(&by.name));
        if shot.kills(game) {
            self.mark();
            let mut requests: Vec<Request> = spent.into_iter().collect();
            requests.extend(succeed(game, &to.name));
            let dead = json!({ "name": to.name, "is_alive": false });
            requests.push(Request::new("/players/set_alive", dead));
            self.send("Announcing that", requests, Then::Told, cx);
            return;
        }
        self.over = Over::Nothing;
        if let Some(spent) = spent {
            self.mark();
            self.send("The shot", vec![spent], Then::Nothing, cx);
        }
    }

    fn run_timer(&mut self, state: &GameStateResponse, cx: &mut Context<App>) {
        let timer = &state.timer;
        if timer.is_running || timer.seconds > 0 {
            let path = if timer.is_running {
                "/timer/stop"
            } else {
                "/timer/start"
            };
            let run = Request::new(path, json!({}));
            self.send("The timer", vec![run], Then::Aside, cx);
        } else {
            self.set_timer(self.today.timer, false, cx);
        }
    }

    fn set_timer(&mut self, seconds: i64, stop: bool, cx: &mut Context<App>) {
        let set = Request::new(format!("/timer/set/{seconds}"), json!({}));
        let set = set.with("start", "false");
        let stop = stop.then(|| Request::new("/timer/stop", json!({})));
        let requests = stop.into_iter().chain([set]).collect();
        self.send("The timer", requests, Then::Aside, cx);
    }

    fn reveal(&mut self, players: Vec<String>, cx: &mut Context<App>) {
        let players = json!({ "players": players });
        self.post("Revealing that", "/game/reveal", players, cx);
    }

    /// Show one more player's character. Whoever is already shown comes last,
    /// so theirs is the one the screens speak of.
    fn reveal_too(&mut self, game: &GameStateBase, name: String, cx: &mut Context<App>) {
        let mut shown = game.revealed_players.clone();
        if shown.last() == Some(&name) {
            return;
        }
        shown.retain(|shown| *shown != name);
        shown.push(name);
        self.reveal(shown, cx);
    }
}

impl Shot {
    /// Whether the player it is aimed at dies.
    pub fn kills(&self, game: &GameStateBase) -> bool {
        let named = |id| game.players.iter().find(|p| p.id == id);
        let (Some(by), Some(to)) = (named(self.by), self.to.and_then(named)) else {
            return false;
        };
        to.is_alive && today::shot_kills(game, &by.name, &to.name) != self.turned
    }
}

/// Their ability can't be used again.
fn spend(name: &str) -> Request {
    let used = json!({ "name": name, "status_effect": "No Ability", "source": name });
    Request::new("/players/add_status_effect", used)
}

/// Everyone but the Minstrel is drunk until dusk tomorrow.
fn play_minstrel(name: &str) -> Request {
    let drunk = json!({ "name": name, "status_effect": "Everyone Is Drunk", "source": name });
    Request::new("/players/add_status_effect", drunk)
}

/// The Scarlet Woman becomes the Demon before the old one dies, so the game
/// never looks won in between.
fn succeed(game: &GameStateBase, dying: &str) -> Option<Request> {
    let (heir, demon) = today::takes_over(game, dying)?;
    let demon = json!({ "name": heir, "character": demon });
    Some(Request::new("/players/set_character", demon))
}
