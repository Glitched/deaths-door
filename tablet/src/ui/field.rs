//! The text field for names. The tablet's keyboard opens while it is `open`;
//! keys of a real keyboard arrive either way.

use std::ops::Range;

use gpui::{
    AnyElement, Bounds, Context, ElementInputHandler, EntityInputHandler, IntoElement,
    KeyDownEvent, Pixels, Point, Styled, UTF16Selection, Window, canvas, div, point, prelude::*,
    px, rgb,
};

use super::plan::LONGEST;
use super::setup::Do;
use super::theme::{self, GOLD, OUTLINE, WHITE, line, u};
use super::{Act, App};

/// What is typed. The caret is always at the end, as names are short.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Field {
    pub text: String,
    pub open: bool,
    /// Being composed by the keyboard, in bytes.
    marked: Option<Range<usize>>,
}

impl Field {
    pub fn set(&mut self, text: &str) {
        self.text = text.to_string();
        self.marked = None;
    }

    pub fn erase(&mut self) {
        self.text.pop();
        self.marked = None;
    }

    /// Replace a range, or what is being composed, or add to the end.
    fn replace(&mut self, range: Option<Range<usize>>, with: &str, marked: bool, most: usize) {
        let end = self.text.len();
        let range = match range {
            Some(range) => self.byte(range.start)..self.byte(range.end),
            None => self.marked.take().unwrap_or(end..end),
        };
        let kept = self.text.chars().count() - self.text[range.clone()].chars().count();
        let letters = with.chars().filter(|c| !c.is_control());
        let with: String = letters.take(most.saturating_sub(kept)).collect();
        self.text.replace_range(range.clone(), &with);
        let new = range.start..range.start + with.len();
        self.marked = (marked && !with.is_empty()).then_some(new);
    }

    /// The byte at a place counted as the system does, in UTF-16.
    fn byte(&self, wide: usize) -> usize {
        let mut count = 0;
        for (at, letter) in self.text.char_indices() {
            if count >= wide {
                return at;
            }
            count += letter.len_utf16();
        }
        self.text.len()
    }

    fn wide(&self, range: Range<usize>) -> Range<usize> {
        let count = |to: usize| self.text[..to].encode_utf16().count();
        count(range.start)..count(range.end)
    }
}

impl App {
    /// The field on the screen, and the most letters it takes.
    fn field(&mut self) -> Option<(&mut Field, usize)> {
        let renames = self.renames();
        let game = self.game_mut()?;
        if renames {
            return Some((&mut game.rename.field, LONGEST));
        }
        let setup = game.setup_mut()?;
        setup.takes_names().then_some(())?;
        Some((&mut setup.field, LONGEST))
    }

    pub(super) fn type_text(&mut self, text: &str, cx: &mut Context<Self>) {
        // Some keyboards send Enter as text.
        if text.contains(['\n', '\r']) {
            let enter = match self.renames() {
                true => Act::Rename,
                false => Act::Setup(Do::Enter),
            };
            return self.act(enter, cx);
        }
        if let Some((field, most)) = self.field() {
            field.replace(None, text, false, most);
        }
        self.typed(cx);
    }

    fn typed(&mut self, cx: &mut Context<Self>) {
        if let Some(game) = self.game_mut() {
            game.rename.problem = None;
            if let Some(setup) = game.setup_mut() {
                setup.problem = None;
            }
        }
        cx.notify();
    }

    /// A key while a player's name is being changed on their sheet.
    pub(super) fn rename_key(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) -> bool {
        match event.keystroke.key.as_str() {
            "enter" | "\n" | "\r" => self.act(Act::Rename, cx),
            "backspace" => {
                if let Some((field, _)) = self.field() {
                    field.erase();
                }
                self.typed(cx);
            }
            "escape" => return false,
            _ => {
                // An open field gets its letters from the system.
                let open = self.game().is_some_and(|game| game.rename.field.open);
                let letters = event.keystroke.key_char.clone().filter(|_| !open);
                let Some(letters) = letters else { return !open };
                self.type_text(&letters, cx);
            }
        }
        true
    }

    /// `act` opens the keyboard for it.
    pub(super) fn render_field(
        &self,
        field: &Field,
        act: Act,
        hint: String,
        room: f32,
        window: &Window,
        cx: &Context<Self>,
    ) -> AnyElement {
        let empty = field.text.is_empty();
        let shown = if empty { hint } else { field.text.clone() };
        let size = theme::fit(&shown, 28., room - 36., window);
        let color = if empty { theme::SPENT } else { WHITE };
        let caret = field
            .open
            .then(|| div().w(u(2.)).h(u(34.)).flex_none().bg(rgb(GOLD)));
        let (before, after) = if empty { (caret, None) } else { (None, caret) };
        let (app, focus, open) = (cx.entity(), self.focus.clone(), field.open);
        let listen = canvas(
            |_, _, _| (),
            move |bounds, _, window, cx| {
                if open {
                    let handler = ElementInputHandler::new(bounds, app);
                    window.handle_input(&focus, handler, cx);
                }
            },
        );
        div()
            .relative()
            .w(u(room))
            .h(u(72.))
            .px(u(16.))
            .flex()
            .flex_none()
            .items_center()
            .rounded(u(theme::CORNER))
            .border(px(1.))
            .border_color(rgb(if field.open { GOLD } else { OUTLINE }))
            .children(before)
            .child(line(shown, size, color))
            .children(after)
            .child(listen.absolute().inset_0())
            .child(self.targets.over(act))
            .into_any_element()
    }
}

impl EntityInputHandler for App {
    fn text_for_range(
        &mut self,
        range: Range<usize>,
        adjusted: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        let (field, _) = self.field()?;
        let range = field.byte(range.start)..field.byte(range.end);
        *adjusted = Some(field.wide(range.clone()));
        Some(field.text[range].to_string())
    }

    fn selected_text_range(
        &mut self,
        _: bool,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        let (field, _) = self.field()?;
        let end = field.text.len();
        Some(UTF16Selection {
            range: field.wide(end..end),
            reversed: false,
        })
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        let game = self.game()?;
        let field = match self.renames() {
            true => &game.rename.field,
            false => &game.setup()?.field,
        };
        Some(field.wide(field.marked.clone()?))
    }

    fn unmark_text(&mut self, _: &mut Window, _: &mut Context<Self>) {
        if let Some((field, _)) = self.field() {
            field.marked = None;
        }
    }

    fn replace_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if range.is_none() {
            return self.type_text(text, cx);
        }
        if let Some((field, most)) = self.field() {
            field.replace(range, text, false, most);
        }
        self.typed(cx);
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        _: Option<Range<usize>>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some((field, most)) = self.field() {
            field.replace(range, text, true, most);
        }
        self.typed(cx);
    }

    fn bounds_for_range(
        &mut self,
        _: Range<usize>,
        field: Bounds<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        // All of it, so that the keyboard never covers any.
        Some(Bounds::from_corners(
            point(field.left(), field.top()),
            field.bottom_right(),
        ))
    }

    fn character_index_for_point(
        &mut self,
        _: Point<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<usize> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_keyboard_composes_and_corrects() {
        let mut field = Field::default();
        field.replace(None, "Zo", true, 14);
        field.replace(None, "Zoë", true, 14);
        assert_eq!(
            (field.text.as_str(), field.marked.clone()),
            ("Zoë", Some(0..4))
        );
        field.replace(None, "Zoë", false, 14);
        field.replace(None, " K", false, 14);
        assert_eq!((field.text.as_str(), field.marked.clone()), ("Zoë K", None));
        field.replace(Some(2..3), "e", false, 14);
        assert_eq!(field.text, "Zoe K");
        field.replace(None, "abcdefghijklmnop\t", false, 14);
        assert_eq!(field.text, "Zoe Kabcdefghi");
        // An emoji is one letter here and two places for the system.
        field.set("🦇b");
        assert_eq!(field.byte(2), 4);
        assert_eq!(field.wide(4..5), 2..3);
    }
}
