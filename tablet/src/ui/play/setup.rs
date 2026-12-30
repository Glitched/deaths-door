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
        let mut plan = Plan::load(&self.folder).unwrap_or_default();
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
        let begun = !game.is_first_night || game.current_night_step != "Dusk";
        if let Some(plan) = plan.filter(|_| !begun) {
            self.open_setup(plan, cx);
        }
    }

    pub(super) fn set_up(&mut self, act: Do, state: &GameStateResponse, cx: &mut Context<App>) {
        let game = Some(state.base.game_id);
        let Some(setup) = self.setup.as_deref_mut() else {
            return;
        };
        // A deal that failed was of what the plan was then.
        self.failed = None;
        match act {
            Do::Go(step) if setup.plan.reaches(step, game) => {
                setup.close();
                setup.plan.step = step;
                setup.plan.save(&self.folder);
            }
            Do::Go(_) => {}
            Do::Resume => self.setup = None,
            Do::Begin => {
                // It is the server's now, and the next game starts afresh.
                self.setup = None;
                Plan::forget(&self.folder);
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

    /// Use new seating, if there is any, and keep the plan.
    pub fn seat(&mut self, table: Option<Table>, cx: &mut Context<App>) {
        let game = self.state.as_ref().map(|state| state.base.game_id);
        let Some(setup) = self.setup.as_deref_mut() else {
            return;
        };
        let request = table.and_then(|table| setup.plan.seat(table, game));
        setup.plan.save(&self.folder);
        if let Some(request) = request {
            self.send("That change", vec![request], Then::Nothing, cx);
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
            Step::Characters if plan.still_dealt(game) => Step::Seats,
            Step::Characters => {
                let ready = plan.bag().missing(plan.cast(), plan.players()).is_none();
                if ready && plan.reaches(Step::Characters, game) {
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
                setup.handing = setup.next_to_look();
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

impl Setup {
    fn next_to_look(&self) -> Option<Handing> {
        let to = self.plan.waiting().into_iter().next()?;
        Some(Handing { to, shown: false })
    }
}
