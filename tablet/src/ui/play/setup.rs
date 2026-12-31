//! Setting up a game, where it concerns the server: dealing it, keeping its
//! names and seats in step, and starting its first night.

use deaths_door::character_type::CharacterType;
use deaths_door::script_name::ScriptName;

use super::super::plan::{MOST, Plan, Regulars, Step, Table};
use super::super::setup::{Do, Handing, Setup};
use super::*;

impl Game {
    pub fn setup(&self) -> Option<&Setup> {
        self.setup.as_deref()
    }

    pub fn setup_mut(&mut self) -> Option<&mut Setup> {
        self.setup.as_deref_mut()
    }

    /// Set up a game, or go on with the one that was being set up.
    pub(super) fn open_setup(&mut self, plan: Plan, cx: &mut Context<App>) {
        self.setup = Some(Box::new(Setup::new(plan)));
        let (id, reply) = (self.id, self.session.read("/game/list"));
        cx.spawn(async move |app, cx| {
            let Ok(Ok(list)) = reply.recv().await else {
                return;
            };
            let list = serde_json::from_str(&list).unwrap_or_default();
            let _ = app.update(cx, |app, cx| {
                let game = app.game_mut().filter(|game| game.id == id);
                if let Some(setup) = game.and_then(Game::setup_mut) {
                    setup.regulars = Regulars::from_games(&list);
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// The new game that was begun before, or an empty one.
    pub(super) fn new_game(&mut self, cx: &mut Context<App>) {
        self.over = Over::Nothing;
        if self.setup.is_some() {
            return;
        }
        let plan = Plan::load(&self.folder).filter(|plan| !plan.is_begun());
        let mut plan = plan.unwrap_or_default();
        let game = self.state.as_ref().map(|state| state.base.game_id);
        if !plan.reaches(plan.step, game) {
            plan.step = Step::Characters;
        }
        self.open_setup(plan, cx);
    }

    /// The same players again, with their old characters forgotten.
    pub(super) fn play_again(&mut self, game: &GameStateBase, cx: &mut Context<App>) {
        let staying = game.players.iter();
        let staying = staying.filter(|p| p.character.category != CharacterType::Traveler);
        let names = staying.map(|p| p.name.clone()).take(MOST).collect();
        let mut plan = Plan::default();
        plan.step = Step::Players;
        plan.table = Table::of(names);
        plan.script = ScriptName::from_str(&game.script_name).unwrap_or(plan.script);
        plan.save(&self.folder);
        self.over = Over::Nothing;
        self.open_setup(plan, cx);
    }

    /// The app was closed after dealing, before the first night began.
    pub(super) fn pick_up_setup(&mut self, game: &GameStateBase, cx: &mut Context<App>) {
        let plan = Plan::load(&self.folder);
        let plan = plan.filter(|plan| plan.still_dealt(Some(game.game_id)));
        match plan.filter(|_| is_new(game)) {
            Some(plan) if plan.is_begun() => self.begun = Some(plan),
            Some(plan) => self.open_setup(plan, cx),
            None => {}
        }
    }

    /// Nothing happened yet since the first night began.
    pub fn can_unbegin(&self, game: &GameStateBase) -> bool {
        let begun = self.begun.as_ref();
        is_new(game) && begun.is_some_and(|plan| plan.still_dealt(Some(game.game_id)))
    }

    /// Back to the seats: somebody still has to see their role.
    pub(super) fn unbegin(&mut self, cx: &mut Context<App>) {
        if let Some(mut plan) = self.begun.take() {
            plan.begin(false);
            plan.save(&self.folder);
            self.open_setup(plan, cx);
            self.follow_setup();
        }
    }

    pub(super) fn set_up(&mut self, act: Do, state: &GameStateResponse, cx: &mut Context<App>) {
        let game = Some(state.base.game_id);
        let Some(setup) = self.setup.as_deref_mut() else {
            return;
        };
        // A deal that failed was of what the plan was then.
        self.failed = None;
        // Going on with a name still in the field means it too.
        if matches!(act, Do::Go(_)) && setup.is_typed() {
            let table = setup.act(Do::Enter);
            if setup.problem.is_some() {
                return;
            }
            self.seat(table, cx);
        }
        let Some(setup) = self.setup.as_deref_mut() else {
            return;
        };
        match act {
            Do::Go(step) if setup.plan.reaches(step, game) => {
                setup.close();
                setup.plan.step = step;
                setup.plan.save(&self.folder);
            }
            Do::Go(_) => {}
            Do::Resume => self.setup = None,
            Do::Begin => {
                // It is the server's now.
                setup.plan.begin(true);
                setup.plan.save(&self.folder);
                self.begun = self.setup.take().map(|setup| setup.plan);
                // Nobody should be able to look again at a character on a phone.
                if state.base.should_reveal_roles {
                    self.show_on_phones(false, cx);
                }
            }
            Do::ShowOnPhones(show) => self.show_on_phones(show, cx),
            act => {
                let table = setup.act(act);
                self.seat(table, cx);
            }
        }
    }

    fn show_on_phones(&mut self, show: bool, cx: &mut Context<App>) {
        let body = json!({ "should_reveal_roles": show });
        let request = Request::new("/players/set_visibility", body);
        self.send("That", vec![request], Then::Nothing, cx);
    }

    /// Use new seating, if there is any, and keep the plan. A game that was
    /// dealt from it hears of what changed.
    pub fn seat(&mut self, table: Option<Table>, cx: &mut Context<App>) {
        let game = self.state.as_ref().map(|state| state.base.game_id);
        let Some(setup) = self.setup.as_deref_mut() else {
            return;
        };
        let request = table.and_then(|table| setup.plan.seat(table, game));
        let requests: Vec<Request> = request.into_iter().chain(setup.plan.claim(game)).collect();
        setup.plan.save(&self.folder);
        if !requests.is_empty() {
            self.send("That change", requests, Then::Nothing, cx);
        }
    }

    pub(super) fn undo_setup(&mut self, cx: &mut Context<App>) {
        if let Some(setup) = self.setup.as_deref_mut() {
            let table = setup.undo();
            self.seat(table, cx);
        }
    }

    pub(super) fn main_of_setup(&mut self, state: &GameStateResponse, cx: &mut Context<App>) {
        let game = Some(state.base.game_id);
        let Some(setup) = self.setup.as_deref_mut() else {
            return;
        };
        let plan = &mut setup.plan;
        let next = match plan.step {
            Step::Script => Step::Players,
            Step::Players => Step::Characters,
            Step::Characters if plan.reaches(Step::Seats, game) => Step::Seats,
            Step::Characters => {
                let ready = plan.bag().missing(plan.cast(), plan.players()).is_none();
                if ready && !plan.still_dealt(game) && plan.reaches(Step::Characters, game) {
                    let deal = vec![plan.deal()];
                    self.send("Dealing", deal, Then::Dealt, cx);
                }
                return;
            }
            Step::Seats => return self.hand_on(state, cx),
        };
        self.set_up(Do::Go(next), state, cx);
    }

    /// Pass the tablet round: to the next player, who shows and hides their
    /// character, and on. After the last one the night can begin.
    fn hand_on(&mut self, state: &GameStateResponse, cx: &mut Context<App>) {
        let Some(setup) = self.setup.as_deref_mut() else {
            return;
        };
        match setup.handing.take() {
            Some(mut handing) if !handing.shown => {
                handing.shown = true;
                setup.handing = Some(handing);
            }
            Some(handing) => {
                setup.plan.has_seen(&handing.to);
                let next = setup.plan.after(&handing.to);
                setup.handing = next.map(|to| Handing { to, shown: false });
                setup.plan.save(&self.folder);
            }
            None => match setup.next_to_look().filter(|_| !setup.by_phone()) {
                Some(next) => {
                    setup.hide();
                    setup.handing = Some(next);
                }
                None => self.set_up(Do::Begin, state, cx),
            },
        }
    }

    /// Keep up with the server, once nothing of ours is on its way.
    pub(super) fn follow_setup(&mut self) {
        let Some(state) = self.state.clone().filter(|_| self.pending == 0) else {
            return;
        };
        if let Some(setup) = self.setup.as_deref_mut() {
            setup.follow(&state);
        }
    }

    /// Mark whoever has looked on their phone since the state before.
    pub(super) fn note_looks(&mut self, before: &[String], state: &GameStateResponse) {
        let mut looked = state.saw_role.iter().filter(|name| !before.contains(name));
        if let Some(setup) = self.setup.as_deref_mut()
            && setup.plan.still_dealt(Some(state.base.game_id))
            && let Some(first) = looked.next()
        {
            setup.plan.has_seen(first);
            looked.for_each(|name| setup.plan.has_seen(name));
            setup.plan.save(&self.folder);
        }
    }

    pub(super) fn was_dealt(&mut self) {
        let Some(state) = self.state.clone() else {
            return;
        };
        if let Some(setup) = self.setup.as_deref_mut() {
            setup.close();
            setup.hide();
            setup.plan.was_dealt(state.base.game_id);
            setup.plan.save(&self.folder);
        }
    }
}

/// The first night has begun, and nobody was woken.
fn is_new(game: &GameStateBase) -> bool {
    game.is_first_night && game.phase == Phase::Night && game.current_night_step == "Dusk"
}

impl Setup {
    fn next_to_look(&self) -> Option<Handing> {
        let to = self.plan.waiting().into_iter().next()?;
        Some(Handing { to, shown: false })
    }
}
