//! Changing the bytes: what the keys, the clipboard and the menu write, and the way back.

use std::hash::{DefaultHasher, Hash as _, Hasher as _};
use std::ops::Range;
use std::time::Duration;

use gpui_kit::component::notification::Notification;
use gpui_kit::component::*;
use gpui_kit::prelude::*;
use gpui_kit::*;
use hex_core::layout::Selection;
use hex_core::pattern::{self, PatternKind};
use hex_core::{ByteOrder, Change, Step};
use rust_i18n::t;
use telaio_app::number::format_integer;

use crate::actions::*;
use crate::state::geometry::Side;
use crate::state::typing::{Edit, Half, Mode, Target};

use super::copying::MAX_COPY;
use super::document::{Content, slice};
use super::root::AppView;

/// How long the map waits for more changes.
const MAP_AFTER: Duration = Duration::from_millis(800);

/// The notification about something that was not written.
struct NotWritten;

/// What tells a text that Hex copied as bytes from any other.
pub(super) fn text_mark(text: &str) -> u64 {
    let mut hasher = DefaultHasher::new();
    text.hash(&mut hasher);
    hasher.finish()
}

impl AppView {
    /// The actions that change the bytes. They only work while the focus is on them.
    pub(super) fn edit_actions(
        &self,
        viewer: Stateful<Div>,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        viewer
            .on_action(cx.listener(|this, _: &ToggleInsert, _, cx| this.toggle_insert(cx)))
            .on_action(cx.listener(|this, _: &Undo, _, cx| this.step_back(true, cx)))
            .on_action(cx.listener(|this, _: &Redo, _, cx| this.step_back(false, cx)))
            .on_action(cx.listener(|this, _: &Delete, _, cx| this.delete(false, cx)))
            .on_action(cx.listener(|this, _: &DeleteBefore, _, cx| this.delete(true, cx)))
            .on_action(cx.listener(|this, _: &Cut, window, cx| this.cut(window, cx)))
            .on_action(cx.listener(|this, _: &Paste, window, cx| this.paste(false, window, cx)))
            .on_action(cx.listener(|this, _: &PasteText, window, cx| this.paste(true, window, cx)))
            .on_action(cx.listener(|this, _: &FillSelection, window, cx| this.ask_fill(window, cx)))
            .on_action(cx.listener(|this, _: &InsertBytes, window, cx| this.ask_count(window, cx)))
    }

    /// Where the keys write in the file on screen. `None` when they do not.
    pub(super) fn target(&self) -> Option<Target> {
        self.document()?.target()
    }

    pub(super) fn set_mode(&mut self, mode: Mode, cx: &mut Context<Self>) {
        if let Some(document) = self.document_mut() {
            document.mode = mode;
            let selection = document.selection;
            // The place after the last byte is only there to insert.
            self.select(selection, cx);
        }
        cx.notify();
    }

    fn toggle_insert(&mut self, cx: &mut Context<Self>) {
        match self.document().map(|document| document.mode) {
            Some(Mode::Overwrite) => self.set_mode(Mode::Insert, cx),
            Some(Mode::Insert) => self.set_mode(Mode::Overwrite, cx),
            _ => {}
        }
    }

    /// Makes a change and moves the cursor.
    pub(super) fn edit(&mut self, edit: Edit, cx: &mut Context<Self>) {
        self.make(edit, false, cx);
    }

    /// `amends` when it is the end of the step before.
    fn make(&mut self, edit: Edit, amends: bool, cx: &mut Context<Self>) {
        let Some(document) = self.document_mut() else {
            return;
        };
        let Content::Ready(buffer) = &mut document.content else {
            return;
        };
        match amends {
            true => buffer.edits.amend(&edit.change),
            false => {
                let pieces = [&document.piece, &document.near];
                let known = |range| slice(pieces, range).map(<[u8]>::to_vec);
                buffer
                    .edits
                    .apply(std::slice::from_ref(&edit.change), known);
            }
        }
        document.show_changes(std::slice::from_ref(&edit.change), None);
        self.after_changes(std::slice::from_ref(&edit.change), cx);
        self.select(edit.selection, cx);
    }

    /// Makes several changes as one step.
    pub(super) fn edit_all(&mut self, id: u64, changes: &[Change], cx: &mut Context<Self>) {
        let Some(document) = self.documents.iter_mut().find(|other| other.id == id) else {
            return;
        };
        let Content::Ready(buffer) = &mut document.content else {
            return;
        };
        buffer.edits.apply(changes, |_| None);
        document.show_changes(changes, None);
        if self.document().is_some_and(|document| document.id == id) {
            self.after_changes(changes, cx);
            if let Some(document) = self.document() {
                let selection = document.selection;
                self.select(selection, cx);
            }
        }
    }

    /// Undoes the last step, or makes again the last one undone.
    pub(super) fn step_back(&mut self, back: bool, cx: &mut Context<Self>) {
        if self.target().is_none() {
            return;
        }
        let Some(document) = self.document_mut() else {
            return;
        };
        let Content::Ready(buffer) = &mut document.content else {
            return;
        };
        let pieces = [&document.piece, &document.near];
        let known = |range| slice(pieces, range).map(<[u8]>::to_vec);
        let step = match back {
            true => buffer.edits.undo(known),
            false => buffer.edits.redo(known),
        };
        let Some(Step { changes, known }) = step else {
            return;
        };
        document.show_changes(&changes, known.as_deref());
        self.after_changes(&changes, cx);
        if let Some(first) = changes.first() {
            self.go(first.at, 1, cx);
        }
    }

    /// What depends on the bytes, once they are others.
    fn after_changes(&mut self, changes: &[Change], cx: &mut Context<Self>) {
        if let Some(document) = self.document_mut() {
            super::opening::read_map(document, MAP_AFTER, cx);
        }
        self.follow_in_search(changes, cx);
        cx.notify();
    }

    /// Writes what the keyboard gives: digits in the side of the bytes, characters in the other.
    fn type_text(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        let side = self.document().map(|document| document.side);
        for char in text.chars().filter(|char| !char.is_control()) {
            match side {
                Some(Side::Hex) => {
                    if let Some(digit) = char.to_digit(16) {
                        self.type_digit(digit as u8, cx);
                    }
                }
                Some(Side::Text) => self.type_char(char, window, cx),
                None => {}
            }
        }
    }

    fn type_digit(&mut self, digit: u8, cx: &mut Context<Self>) {
        let (Some(target), Some(document)) = (self.target(), self.document()) else {
            return;
        };
        let before = document.half;
        let now = document
            .slice(target.at()..target.at() + 1)
            .and_then(|bytes| bytes.first().copied());
        let (edit, half) = target.digit(digit, before, now);
        if let Some(edit) = edit {
            self.make(edit, before.is_some_and(|half| half.written), cx);
        } else if let Some(Half { at, .. }) = half {
            self.select(Selection::at(at), cx);
        }
        // Moving the cursor forgets it.
        if let Some(document) = self.document_mut() {
            document.half = half;
        }
    }

    fn type_char(&mut self, char: char, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(target), Some(document)) = (self.target(), self.document()) else {
            return;
        };
        let encoding = document.encoding;
        match encoding.encode(char.encode_utf8(&mut [0; 4])) {
            // Half a character would be another one.
            Ok(bytes) if bytes.len() as u64 > target.room() => {}
            Ok(bytes) => {
                if let Some(edit) = target.write(&bytes) {
                    self.edit(edit, cx);
                }
            }
            Err(char) => {
                let name = encoding.full_name();
                let text = t!("find.not_in_encoding", encoding = name, char = char);
                not_written(&text, window, cx);
            }
        }
    }

    pub(super) fn delete(&mut self, before: bool, cx: &mut Context<Self>) {
        let (Some(target), Some(document)) = (self.target(), self.document()) else {
            return;
        };
        let (filler, encoding) = (self.settings.filler, document.encoding);
        let edit = target.delete(before, |at, len| filler.span(encoding, at, len));
        if let Some(edit) = edit {
            self.edit(edit, cx);
        }
    }

    fn cut(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(target) = self.target().filter(|target| target.insert) else {
            return;
        };
        self.copy_hex(window, cx);
        // One that is too long is not copied, so it stays.
        if target.selection.count() <= MAX_COPY {
            self.delete(false, cx);
        }
    }

    /// Writes what is in the clipboard. The digits that Hex copied are always bytes; any other text
    /// is bytes or text as the side of the cursor is, unless it is asked `as_text`.
    fn paste(&mut self, as_text: bool, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(target), Some(document)) = (self.target(), self.document()) else {
            return;
        };
        let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) else {
            return;
        };
        let (encoding, side) = (document.encoding, document.side);
        let ours = self.copied == Some(text_mark(&text));
        let kind = match as_text || (side == Side::Text && !ours) {
            true => PatternKind::Text,
            false => PatternKind::Hex,
        };
        let bytes = match pattern::parse(&text, kind, encoding, ByteOrder::Little) {
            Ok(bytes) => bytes,
            Err(pattern::PatternError::NotInEncoding(char)) => {
                let name = encoding.full_name();
                let text = t!("find.not_in_encoding", encoding = name, char = char);
                return not_written(&text, window, cx);
            }
            Err(_) => return not_written(&t!("paste.not_hex"), window, cx),
        };
        if bytes.len() as u64 > MAX_COPY {
            return not_written(&t!("copy.too_large"), window, cx);
        }
        if bytes.len() as u64 > target.room() {
            let text = t!(
                "paste.cut",
                count = format_integer(target.room()),
                total = format_integer(bytes.len() as u64)
            );
            not_written(&text, window, cx);
        }
        if let Some(edit) = target.write(&bytes) {
            self.edit(edit, cx);
        }
    }
}

pub(super) fn not_written(text: &str, window: &mut Window, cx: &mut App) {
    let warning = Notification::warning(text.to_string()).id::<NotWritten>();
    window.push_notification(warning, cx);
}

/// The text of the keyboard, with its dead keys and its input methods.
impl EntityInputHandler for AppView {
    fn text_for_range(
        &mut self,
        _range: Range<usize>,
        _adjusted: &mut Option<Range<usize>>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<String> {
        None
    }

    fn selected_text_range(
        &mut self,
        _ignore_disabled_input: bool,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        Some(UTF16Selection {
            range: 0..0,
            reversed: false,
        })
    }

    fn marked_text_range(
        &self,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<Range<usize>> {
        let length = self.composing.encode_utf16().count();
        (length > 0).then_some(0..length)
    }

    fn unmark_text(&mut self, _window: &mut Window, _cx: &mut Context<Self>) {
        self.composing.clear();
    }

    fn replace_text_in_range(
        &mut self,
        _range: Option<Range<usize>>,
        text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.composing.clear();
        self.type_text(text, window, cx);
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        _range: Option<Range<usize>>,
        text: &str,
        _selected: Option<Range<usize>>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) {
        self.composing = text.to_string();
    }

    fn bounds_for_range(
        &mut self,
        _range: Range<usize>,
        _bounds: Bounds<Pixels>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        // The window of the input method goes under the cursor.
        self.cursor_bounds()
    }

    fn character_index_for_point(
        &mut self,
        _point: Point<Pixels>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<usize> {
        None
    }
}
