//! Reading what happened, and going back in it.

use deaths_door::routes::game::HistoryResponse;
use uuid::Uuid;

use super::super::rewind::Do;
use super::super::story::Story;
use super::*;

impl Game {
    /// Whether the nights have to stay covered: the town may see the screen.
    pub fn covers_nights(&self) -> bool {
        let day = self.story.as_ref().is_some_and(|story| story.by_day());
        day && self.peek.is_none()
    }

    /// Of two versions of a game, whether this is the copy. `None` when there
    /// is only one.
    pub fn playing_copy(&self, game: Uuid) -> Option<bool> {
        let [first, copy] = self.versions?;
        [first, copy].contains(&game).then_some(game == copy)
    }

    pub(super) fn open_rewind(&mut self, cx: &mut Context<App>) {
        self.over = Over::Nothing;
        self.peek = None;
        self.rewind = Some(Box::default());
        self.follow_story(cx);
        if let Some(rewind) = &self.rewind {
            rewind.show_latest();
        }
    }

    /// Read the story again if it is on the screen, or all there is to undo,
    /// and something has happened.
    pub(super) fn follow_story(&mut self, cx: &mut Context<App>) {
        let shown = self.rewind.is_some() || matches!(self.over, Over::Sheet(_));
        let wanted = shown || (self.past.is_empty() && self.setup.is_none());
        let Some(state) = self.state.as_ref().filter(|_| wanted) else {
            return;
        };
        let tag = state.base.state_tag;
        if self.story_at.as_ref() == Some(&tag) {
            return;
        }
        self.story_at = Some(tag);
        let (id, reply) = (self.id, self.session.read("/game/history"));
        cx.spawn(async move |app, cx| {
            let Ok(reply) = reply.recv().await else {
                return;
            };
            let story = reply.and_then(|history| {
                let history = serde_json::from_str::<HistoryResponse>(&history);
                let story = history.map_err(anyhow::Error::from).and_then(Story::read);
                story.map_err(|error| error.to_string())
            });
            let _ = app.update(cx, |app, cx| {
                let game = app.game_mut().filter(|game| game.id == id);
                // Something else may have happened since.
                let game = game.filter(|game| game.story_at.as_ref() == Some(&tag));
                let Some(game) = game else { return };
                match story {
                    Ok(story) => {
                        game.story = Some(Rc::new(story));
                        game.unread = None;
                    }
                    Err(error) => {
                        eprintln!("deaths-door: can't read what happened: {error}");
                        game.story = None;
                        game.story_at = None;
                        game.unread = Some(error);
                    }
                }
                if let Some(rewind) = &mut game.rewind {
                    rewind.picked = None;
                    rewind.show_latest();
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// The story, unless the game has moved on from it.
    pub(super) fn current_story(&self) -> Option<Rc<Story>> {
        let game = &self.state.as_ref()?.base;
        let story = self.story.as_ref()?;
        (story.game == game.game_id && story.version == game.version).then(|| story.clone())
    }

    pub(super) fn rewind(&mut self, act: Do, cx: &mut Context<App>) {
        let Some(rewind) = self.rewind.as_deref_mut() else {
            return;
        };
        let columns = self.story.as_ref().map_or(0, |story| story.parts.len());
        let last = self.story.as_ref().map_or(0, |story| story.things.len());
        if rewind.look(&act, columns) {
            return;
        }
        let picked = rewind.picked;
        match act {
            Do::Pick(thing) => {
                let same = picked == Some(thing) || thing + 1 >= last;
                rewind.picked = (!same).then_some(thing);
                // What was just done is settled once something else is looked at.
                rewind.undone.clear();
            }
            Do::Cancel => rewind.picked = None,
            Do::Close => {
                self.rewind = None;
                self.peek = None;
            }
            Do::Copy => {
                if let Some(picked) = picked {
                    self.go_back(picked, How::Copy, cx);
                }
            }
            Do::UndoOne => self.undo_last(cx),
            Do::PutBack => self.put_back(cx),
            Do::Switch => self.switch(cx),
            Do::Earlier | Do::Later => {}
        }
    }

    pub(super) fn main_of_rewind(&mut self, cx: &mut Context<App>) {
        let Some(rewind) = self.rewind.as_deref() else {
            return;
        };
        match rewind.picked {
            Some(picked) => self.go_back(picked, How::Undo, cx),
            None if !rewind.undone.is_empty() => self.rewind(Do::Close, cx),
            None => self.undo_last(cx),
        }
    }

    pub(super) fn undo_last(&mut self, cx: &mut Context<App>) {
        let last = self.story.as_ref().map_or(0, |story| story.things.len());
        if last > 1 {
            self.go_back(last - 2, How::Undo, cx);
        }
    }

    /// A key while the story is on the screen.
    pub fn rewind_key(&self, key: &str) -> Option<Act> {
        let rewind = self.rewind.as_deref()?;
        let last = self.story.as_ref()?.things.len().checked_sub(1)?;
        let at = rewind.picked.unwrap_or(last);
        let act = match key {
            "enter" => return Some(Act::Main),
            "backspace" => return Some(Act::Undo),
            "up" if at > 0 => Do::Pick(at - 1),
            "down" if at < last => Do::Pick(at + 1),
            "left" => Do::Earlier,
            "right" => Do::Later,
            "escape" if rewind.picked.is_some() => Do::Cancel,
            "escape" => Do::Close,
            _ => return None,
        };
        Some(Act::Rewind(act))
    }

    fn go_back(&mut self, thing: usize, how: How, cx: &mut Context<App>) {
        let (Some(story), Some(before)) = (self.current_story(), self.before(how)) else {
            return;
        };
        if self.pending > 0 {
            return;
        }
        let version = story.version_after(thing);
        let request = match how {
            How::Undo => Request::new("/game/rewind", json!({ "to_version": version })),
            How::Copy => Request::new("/game/fork", json!({ "from_version": version })),
        };
        let then = Then::WentBack(version, Box::new(before));
        self.send("Going back", vec![request], then, cx);
    }

    /// How everything is now, to come back to.
    pub(super) fn before(&self, how: How) -> Option<Before> {
        Some(Before {
            how,
            game: self.state.as_ref()?.base.game_id,
            here: self.checkpoint()?,
            past: self.past.clone(),
        })
    }

    pub(super) fn went_back(&mut self, version: i64, before: Before) {
        let past = before.past.clone();
        // The first thing done from there still knows what was chosen then.
        let known = past.first().is_some_and(|first| first.version <= version);
        let next = past.iter().position(|c| c.version >= version);
        self.past = past;
        match next.filter(|_| known) {
            Some(next) => {
                let then = self.past[next].clone();
                self.past.truncate(next);
                self.restore(then);
            }
            None if known => self.restore(before.here.clone()),
            None => {
                self.past.clear();
                self.drafts.clear();
                self.place = Place::Step;
            }
        }
        // What was open then needn't be now.
        self.today.new_nomination();
        self.today.view = self.first_view();
        if let (How::Copy, Some(state)) = (before.how, &self.state) {
            self.versions = Some([before.game, state.base.game_id]);
        }
        if let Some(rewind) = self.rewind.as_deref_mut() {
            rewind.picked = None;
            rewind.undone.push(before);
            // Undone the short way before, and no longer what comes next.
            self.undone.clear();
        } else {
            self.undone.push(before);
        }
    }

    /// Where a day picks up again.
    fn first_view(&self) -> View {
        let state = self.state.as_ref();
        match state.is_some_and(|state| !state.base.deaths_to_announce.is_empty()) {
            true => View::Dawn,
            false => View::Town,
        }
    }

    fn put_back(&mut self, cx: &mut Context<App>) {
        let Some(rewind) = self.rewind.as_deref().filter(|_| self.pending == 0) else {
            return;
        };
        let Some(before) = rewind.undone.last().cloned() else {
            return;
        };
        let mut requests = vec![match before.how {
            How::Undo => Request::new("/game/redo", json!({})),
            How::Copy => Request::new("/game/load", json!({ "game_id": before.game })),
        }];
        // A vote that was open went with it.
        requests.extend(before.here.recount(None));
        let then = Then::PutBack(Box::new(before));
        self.send("Putting it back", requests, then, cx);
    }

    pub(super) fn was_put_back(&mut self, before: Before) {
        self.past = before.past;
        self.restore(before.here);
        if before.how == How::Copy {
            self.versions = None;
        }
        if let Some(rewind) = self.rewind.as_deref_mut() {
            rewind.picked = None;
            rewind.undone.pop();
        } else {
            self.undone.pop();
        }
    }

    /// Between a game and its copy.
    fn switch(&mut self, cx: &mut Context<App>) {
        let playing = self.state.as_ref().map(|state| state.base.game_id);
        let (Some([first, copy]), Some(playing)) = (self.versions, playing) else {
            return;
        };
        let other = if playing == copy { first } else { copy };
        if let Some(rewind) = self.rewind.as_deref_mut().filter(|_| self.pending == 0) {
            rewind.picked = None;
            rewind.undone.clear();
            let load = Request::new("/game/load", json!({ "game_id": other }));
            self.send("Switching", vec![load], Then::Place(Place::Step), cx);
        }
    }
}
