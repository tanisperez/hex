//! The search: the bar with the query and the list of results in the place of the inspector.

use std::ops::Range;
use std::time::Duration;

use gpui_kit::assets::IconName;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::notification::Notification;
use gpui_kit::component::*;
use gpui_kit::prelude::*;
use gpui_kit::*;
use hex_core::pattern::{self, PatternError, PatternKind};
use hex_core::{Change, Span, Text, copy};
use hex_file::{CONTEXT_AFTER, Found, Hit, Running, places, search};
use rust_i18n::t;
use telaio_app::number::format_integer;
use telaio_ui::components::{
    HoverInput, IconButton, SecondaryButton, SegmentedControl, SegmentedItem,
    scrollbar::list_overlay,
};

use crate::actions::*;
use crate::state::format;
use crate::state::locale::plural;
use crate::state::typing::Edit;
use crate::theme::metrics::{
    FIND_BAR_HEIGHT, FIND_DETAIL_MIN_WINDOW, FIND_FIELD_WIDTH, PANEL_PADDING, RADIUS_SM,
    REPLACE_BAR_HEIGHT, RESULT_HEIGHT, SCROLLBAR_GUTTER,
};
use crate::theme::{BytePalette, PaletteExt};

use super::document::Work;
use super::inspector::{panel, panel_header, panel_title};
use super::keys::with_hint;
use super::opening::reason;
use super::paint::Hits;
use super::root::AppView;

/// How long the search waits for more letters.
const TYPING: Duration = Duration::from_millis(120);
/// How often the progress of a long search shows.
const PROGRESS_EVERY: Duration = Duration::from_millis(200);
/// How many of the bytes searched the bar shows.
const SHOWN_BYTES: usize = 16;
/// The most places that are replaced at once.
const MAX_REPLACED: usize = 1_000_000;

/// The first bytes of some, as the interface writes them.
pub(super) fn shown_bytes(bytes: &[u8], uppercase: bool) -> String {
    let mut shown = copy::copy(
        &bytes[..bytes.len().min(SHOWN_BYTES)],
        copy::CopyFormat::Hex,
        hex_core::Encoding::Ascii,
        uppercase,
    );
    if bytes.len() > SHOWN_BYTES {
        shown.push('\u{2026}');
    }
    shown
}

/// The search bar, the same for every file.
pub(super) struct FindBar {
    pub open: bool,
    /// Whether it shows what goes in the place of the results.
    pub replacing: bool,
    kind: PatternKind,
    input: Entity<InputState>,
    replacement: Entity<InputState>,
    scroll: UniformListScrollHandle,
    _typed: [Subscription; 2],
}

/// The results in one file.
pub(super) struct Search {
    needle: Vec<u8>,
    running: Running,
    found: Found,
    done: bool,
    failure: Option<String>,
    current: Option<usize>,
    /// Whether the cursor stays where it is when the results come: it looks again after a change.
    quiet: bool,
    _tasks: [Task<()>; 2],
}

impl Search {
    fn range(&self, hit: &Hit) -> Range<u64> {
        hit.offset..hit.offset + self.needle.len() as u64
    }

    /// Moves the results after a change. The ones it breaks go away.
    fn follow(&mut self, change: &Change) {
        let len = self.needle.len() as u64;
        let (at, gone, added) = (change.at, change.at + change.removed, change.added_len());
        let current = self.current.and_then(|index| self.found.hits.get(index));
        let current = current.map(|hit| hit.offset);
        let moved = |offset: u64| match offset {
            offset if offset + len <= at => Some(offset),
            offset if offset >= gone => Some(offset - change.removed + added),
            _ => None,
        };
        self.found.hits.retain_mut(|hit| {
            moved(hit.offset)
                .map(|offset| hit.offset = offset)
                .is_some()
        });
        let current = current.and_then(moved);
        self.current = current.and_then(|offset| {
            let hits = &self.found.hits;
            hits.binary_search_by_key(&offset, |hit| hit.offset).ok()
        });
    }
}

impl FindBar {
    pub fn new(window: &mut Window, cx: &mut Context<AppView>) -> Self {
        let input = cx.new(|cx| InputState::new(window, cx));
        let typed = cx.subscribe_in(&input, window, |view, _, event, window, cx| match event {
            InputEvent::Change => view.sync_search(cx),
            InputEvent::PressEnter { shift, .. } => {
                view.next_hit(if *shift { -1 } else { 1 }, window, cx)
            }
            _ => {}
        });
        let replacement = cx.new(|cx| InputState::new(window, cx));
        let written = cx.subscribe_in(&replacement, window, |view, _, event, _, cx| match event {
            InputEvent::Change => cx.notify(),
            InputEvent::PressEnter { .. } => view.replace(cx),
            _ => {}
        });
        FindBar {
            open: false,
            replacing: false,
            replacement,
            kind: PatternKind::Text,
            input,
            scroll: UniformListScrollHandle::new(),
            _typed: [typed, written],
        }
    }
}

impl AppView {
    pub(super) fn open_find(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.has_bytes() || window.has_active_dialog(cx) {
            return;
        }
        self.find.open = true;
        self.find.input.update(cx, |input, cx| {
            input.focus(window, cx);
            input.select_all(window, cx);
        });
        self.sync_search(cx);
        cx.notify();
    }

    /// Opens the bar with what goes in the place of the results.
    pub(super) fn open_replace(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let again = self.find.open;
        self.find.replacing = true;
        self.open_find(window, cx);
        if again {
            let replacement = self.find.replacement.clone();
            replacement.update(cx, |input, cx| input.focus(window, cx));
        }
    }

    pub(super) fn close_find(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.find.open = false;
        self.find.replacing = false;
        for document in &mut self.documents {
            document.search = None;
        }
        self.focus.focus(window, cx);
        cx.notify();
    }

    /// Opens the bar with some bytes to look for.
    pub(super) fn find_bytes(&mut self, bytes: &[u8], window: &mut Window, cx: &mut Context<Self>) {
        let text = copy::copy(
            bytes,
            copy::CopyFormat::Hex,
            hex_core::Encoding::Ascii,
            self.settings.uppercase,
        );
        self.find.kind = PatternKind::Hex;
        self.find
            .input
            .update(cx, |input, cx| input.set_value(text, window, cx));
        self.open_find(window, cx);
    }

    fn set_kind(&mut self, kind: PatternKind, cx: &mut Context<Self>) {
        self.find.kind = kind;
        self.sync_search(cx);
        cx.notify();
    }

    /// The bytes of the query for the file on screen.
    fn needle(&self, cx: &App) -> Result<Vec<u8>, PatternError> {
        let Some(document) = self.document() else {
            return Ok(Vec::new());
        };
        let query = self.find.input.read(cx).value();
        let order = document.order(self.settings.byte_order);
        pattern::parse(&query, self.find.kind, document.encoding, order)
    }

    /// Searches again when the query, the encoding or the file are others.
    pub(super) fn sync_search(&mut self, cx: &mut Context<Self>) {
        self.look(false, cx);
    }

    fn look(&mut self, quiet: bool, cx: &mut Context<Self>) {
        if !self.find.open {
            return;
        }
        let needle = self.needle(cx).unwrap_or_default();
        let Some(document) = self.document_mut() else {
            return;
        };
        if document
            .search
            .as_ref()
            .is_some_and(|search| search.needle == needle)
        {
            return;
        }
        document.search = None;
        cx.notify();
        let Some(source) = document.snapshot() else {
            return;
        };
        if needle.is_empty() {
            return;
        }
        let id = document.id;
        let running = Running::default();
        let progress = running.0.clone();
        let wanted = needle.clone();
        let look = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(TYPING).await;
            let found = cx
                .background_spawn(async move { search(&source, &wanted, &progress) })
                .await;
            let _ = this.update(cx, |view, cx| view.search_done(id, found, cx));
        });
        let tick = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(PROGRESS_EVERY).await;
                let going = this.update(cx, |view, cx| {
                    let document = view.documents.iter().find(|other| other.id == id);
                    let search = document.and_then(|document| document.search.as_ref());
                    let going = search.is_some_and(|search| !search.done);
                    if going {
                        cx.notify();
                    }
                    going
                });
                if !going.unwrap_or(false) {
                    return;
                }
            }
        });
        document.search = Some(Search {
            needle,
            running,
            found: Found::default(),
            done: false,
            failure: None,
            current: None,
            quiet,
            _tasks: [look, tick],
        });
    }

    fn search_done(&mut self, id: u64, found: std::io::Result<Found>, cx: &mut Context<Self>) {
        let active = self.document().is_some_and(|document| document.id == id);
        let Some(document) = self.documents.iter_mut().find(|other| other.id == id) else {
            return;
        };
        let from = document.selection.first();
        let Some(search) = &mut document.search else {
            return;
        };
        search.done = true;
        match found {
            Ok(found) => {
                search.found = found;
                // The first one from the cursor, or the first of the file.
                let hits = &search.found.hits;
                let next = hits.partition_point(|hit| hit.offset < from);
                let next = if next < hits.len() { next } else { 0 };
                if active && !search.quiet && !hits.is_empty() {
                    self.show_hit(next, cx);
                }
            }
            Err(error) => {
                log::warn!("a file cannot be searched: {error}");
                search.failure = Some(reason(&error));
            }
        }
        cx.notify();
    }

    /// The results after some changes.
    pub(super) fn follow_in_search(&mut self, changes: &[Change], cx: &mut Context<Self>) {
        let Some(document) = self.document_mut() else {
            return;
        };
        let Some(mut search) = document.search.take() else {
            return;
        };
        match changes {
            [only] if search.done => {
                search.follow(only);
                let (from, to) = (only.at, only.at + only.added_len());
                let hits = &mut search.found.hits;
                let first = hits.partition_point(|hit| hit.offset + CONTEXT_AFTER as u64 <= from);
                for hit in hits[first..]
                    .iter_mut()
                    .take_while(|hit| hit.offset - (hit.before as u64) < to)
                {
                    // What is around them is on screen, so it is in memory.
                    let start = hit.offset - hit.before as u64;
                    let end = (hit.offset + CONTEXT_AFTER as u64).min(document.len());
                    if let Some(bytes) = document.slice(start..end) {
                        hit.context = bytes.to_vec();
                    }
                }
                document.search = Some(search);
            }
            // It looks in the bytes of before.
            _ => {
                drop(search);
                self.look(true, cx);
            }
        }
    }

    /// The bytes that go in the place of a result, and how many of them only fill it.
    fn replacement(&self, cx: &App) -> Result<(Vec<u8>, usize), String> {
        let (Some(document), Ok(needle)) = (self.document(), self.needle(cx)) else {
            return Ok((Vec::new(), 0));
        };
        let text = self.find.replacement.read(cx).value();
        let order = document.order(self.settings.byte_order);
        let mut bytes = pattern::parse(&text, self.find.kind, document.encoding, order)
            .map_err(|error| self.explain(&error))?;
        if document.is_inserting() || needle.is_empty() {
            return Ok((bytes, 0));
        }
        let Some(spare) = needle.len().checked_sub(bytes.len()) else {
            let more = bytes.len() - needle.len();
            return Err(plural("replace.too_long", more));
        };
        let filler = self.settings.filler.bytes(document.encoding);
        let blanks = filler
            .iter()
            .cycle()
            .skip(bytes.len() % filler.len().max(1));
        bytes.extend(blanks.take(spare));
        Ok((bytes, spare))
    }

    /// Whether there is something to replace and it can be.
    fn can_replace(&self, cx: &App) -> bool {
        self.target().is_some()
            && self.replacement(cx).is_ok()
            && self
                .document()
                .and_then(|document| document.search.as_ref())
                .is_some_and(|search| search.done && !search.found.hits.is_empty())
    }

    /// Replaces the result of now and goes to the next one.
    fn replace(&mut self, cx: &mut Context<Self>) {
        if !self.can_replace(cx) {
            return;
        }
        let (Ok((bytes, _)), Some(document)) = (self.replacement(cx), self.document()) else {
            return;
        };
        let Some(search) = &document.search else {
            return;
        };
        let Some(hit) = search.found.hits.get(search.current.unwrap_or(0)) else {
            return;
        };
        let after = hit.offset + bytes.len() as u64;
        let range = search.range(hit);
        let change = Change::new(range.start, range.end - range.start, Span::new(&bytes));
        self.edit(
            Edit {
                change,
                selection: document.selection,
            },
            cx,
        );
        let hits = match self
            .document()
            .and_then(|document| document.search.as_ref())
        {
            Some(search) => &search.found.hits,
            None => return,
        };
        let next = hits.partition_point(|hit| hit.offset < after);
        let next = if next < hits.len() { next } else { 0 };
        match hits.is_empty() {
            true => self.go(range.start, 1, cx),
            false => self.show_hit(next, cx),
        }
    }

    /// Replaces every result as one step.
    fn replace_all(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.can_replace(cx) {
            return;
        }
        let (Ok((bytes, _)), Ok(needle)) = (self.replacement(cx), self.needle(cx)) else {
            return;
        };
        let Some((id, snapshot)) = self
            .document()
            .and_then(|document| Some((document.id, document.snapshot()?)))
        else {
            return;
        };
        let running = self.start_work(id, Work::Replacing, cx);
        cx.spawn_in(window, async move |this, cx| {
            let found = cx
                .background_spawn(async move {
                    let removed = needle.len() as u64;
                    let found = places(&snapshot, &needle, MAX_REPLACED, &running.0)?;
                    let span = Span::new(&bytes);
                    std::io::Result::Ok(found.map(|(places, more)| {
                        let changes: Vec<Change> = places
                            .into_iter()
                            .map(|at| Change::new(at, removed, span.clone()))
                            .collect();
                        (changes, more)
                    }))
                })
                .await;
            let _ = this.update_in(cx, |view, window, cx| {
                if let Some(document) = view.documents.iter_mut().find(|other| other.id == id) {
                    document.busy = None;
                }
                cx.notify();
                match found {
                    Ok(Some((changes, more))) => {
                        view.edit_all(id, &changes, cx);
                        let mut text = plural("replace.done", changes.len());
                        if more {
                            text = format!("{text} {}", t!("replace.more"));
                        }
                        window.push_notification(Notification::success(text), cx);
                    }
                    Ok(None) => {}
                    Err(error) => {
                        log::warn!("a file cannot be read: {error}");
                        window.push_notification(Notification::error(reason(&error)), cx);
                    }
                }
            });
        })
        .detach();
    }

    /// The row under the search.
    pub(super) fn render_replace_bar(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let palette = cx.palette();
        let replacement = self.replacement(cx);
        let can = self.can_replace(cx);
        let written = !self.find.replacement.read(cx).value().is_empty();
        let detail = match &replacement {
            Err(why) => Some((palette.danger, why.clone())),
            Ok((bytes, spare)) if written && !bytes.is_empty() => {
                let bytes = shown_bytes(bytes, self.settings.uppercase);
                let mut text = t!("replace.writes", bytes = bytes).into_owned();
                if *spare > 0 {
                    text = format!("{text}: {}", plural("replace.spare", *spare));
                }
                Some((palette.fg_muted, text))
            }
            Ok(_) => None,
        };
        h_flex()
            .id("replace")
            .key_context(FIND_BAR)
            .flex_none()
            .h(px(REPLACE_BAR_HEIGHT))
            .gap(px(10.0))
            .pl(px(16.0))
            .pr(px(10.0))
            .pb(px(4.0))
            .bg(palette.surface)
            .border_b_1()
            .border_color(palette.border)
            .child(
                HoverInput::new(
                    "find-replacement",
                    &self.find.replacement,
                    Input::new(&self.find.replacement)
                        .prefix(
                            Icon::new(IconName::Replace)
                                .with_size(px(14.0))
                                .text_color(palette.fg_muted),
                        )
                        .cleanable(true),
                )
                .invalid(replacement.is_err())
                .w(px(FIND_FIELD_WIDTH)),
            )
            .child(
                SecondaryButton::new("replace-one", t!("action.replace_one"))
                    .disabled(!can)
                    .on_click(cx.listener(|this, _, _, cx| this.replace(cx))),
            )
            .child(
                SecondaryButton::new("replace-all", t!("action.replace_all"))
                    .disabled(!can)
                    .on_click(cx.listener(|this, _, window, cx| this.replace_all(window, cx))),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_size(px(12.0))
                    .when_some(detail, |place, (color, text)| {
                        place.text_color(color).child(text)
                    }),
            )
    }

    /// Goes to a result.
    fn show_hit(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some(search) = self
            .document_mut()
            .and_then(|document| document.search.as_mut())
        else {
            return;
        };
        let Some(hit) = search.found.hits.get(index) else {
            return;
        };
        let range = search.range(hit);
        search.current = Some(index);
        self.find
            .scroll
            .scroll_to_item(index, ScrollStrategy::Nearest);
        self.go(range.start, range.end - range.start, cx);
    }

    /// Goes to the next result, or to the one before. After the last one comes the first.
    pub(super) fn next_hit(&mut self, by: isize, window: &mut Window, cx: &mut Context<Self>) {
        if !self.find.open {
            return self.open_find(window, cx);
        }
        let Some(search) = self
            .document()
            .and_then(|document| document.search.as_ref())
        else {
            return;
        };
        let count = search.found.hits.len() as isize;
        if count == 0 {
            return;
        }
        let index = match search.current {
            Some(current) => (current as isize + by).rem_euclid(count),
            None => 0,
        };
        self.show_hit(index as usize, cx);
    }

    /// The results that are on screen.
    pub(super) fn hits_in(&self, seen: &Range<u64>) -> Hits {
        let Some(search) = self
            .document()
            .and_then(|document| document.search.as_ref())
        else {
            return Hits::default();
        };
        let hits = &search.found.hits;
        let first = hits.partition_point(|hit| search.range(hit).end <= seen.start);
        Hits {
            ranges: hits[first..]
                .iter()
                .take_while(|hit| hit.offset < seen.end)
                .map(|hit| search.range(hit))
                .collect(),
            current: search
                .current
                .and_then(|index| hits.get(index))
                .map(|hit| search.range(hit)),
        }
    }

    /// Where the results go in a map `height` pixels high, once for each pixel.
    pub(super) fn hit_places(&self, height: f32) -> Vec<f32> {
        let Some(document) = self.document() else {
            return Vec::new();
        };
        let Some(search) = &document.search else {
            return Vec::new();
        };
        let len = document.len().max(1) as f64;
        let mut places: Vec<f32> = search
            .found
            .hits
            .iter()
            .map(|hit| (hit.offset as f64 / len * f64::from(height)).round() as f32)
            .collect();
        places.dedup();
        places
    }

    /// Whether the results take the place of the inspector: once something is searched.
    pub(super) fn shows_results(&self) -> bool {
        self.document()
            .is_some_and(|document| document.search.is_some())
    }

    pub(super) fn render_find_bar(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let palette = cx.palette();
        let needle = self.needle(cx);
        let wide = f32::from(window.viewport_size().width) >= FIND_DETAIL_MIN_WINDOW;
        let weak = cx.weak_entity();
        let kinds = [
            (PatternKind::Text, t!("find.text")),
            (PatternKind::Hex, t!("find.hex")),
            (PatternKind::Number, t!("find.number")),
        ]
        .into_iter()
        .fold(
            SegmentedControl::new("find-kind"),
            |control, (kind, label)| {
                let weak = weak.clone();
                control.item(
                    SegmentedItem::new(label.into_owned())
                        .selected(kind == self.find.kind)
                        .on_click(move |_, cx| {
                            let _ = weak.update(cx, |view, cx| view.set_kind(kind, cx));
                        }),
                )
            },
        );
        let search = self
            .document()
            .and_then(|document| document.search.as_ref());
        let any = search.is_some_and(|search| !search.found.hits.is_empty());
        let detail = match &needle {
            Err(error) => Some((palette.danger, self.explain(error))),
            Ok(bytes) if !bytes.is_empty() && wide => {
                let shown = shown_bytes(bytes, self.settings.uppercase);
                Some((
                    palette.fg_muted,
                    t!("find.looks", bytes = shown).into_owned(),
                ))
            }
            Ok(_) => None,
        };
        let place = search.map(|search| self.place_text(search));
        h_flex()
            .id("find")
            .key_context(FIND_BAR)
            .flex_none()
            .h(px(FIND_BAR_HEIGHT))
            .gap(px(10.0))
            .pl(px(16.0))
            .pr(px(10.0))
            .bg(palette.surface)
            // The row to replace is part of the same bar.
            .when(!self.find.replacing, |bar| {
                bar.border_b_1().border_color(palette.border)
            })
            .child(
                HoverInput::new(
                    "find-query",
                    &self.find.input,
                    Input::new(&self.find.input)
                        .prefix(
                            Icon::new(IconName::Search)
                                .with_size(px(14.0))
                                .text_color(palette.fg_muted),
                        )
                        .cleanable(true),
                )
                .invalid(needle.is_err())
                .w(px(FIND_FIELD_WIDTH)),
            )
            .child(kinds)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_size(px(12.0))
                    .when_some(detail, |place, (color, text)| {
                        place.text_color(color).child(text)
                    }),
            )
            .children(place.map(|text| {
                div()
                    .flex_none()
                    .text_size(px(12.0))
                    .text_color(palette.fg_muted)
                    .child(text)
            }))
            .child(
                IconButton::new("find-previous", IconName::ChevronUp)
                    .tooltip(with_hint(t!("action.find_previous"), &FindPrevious, cx))
                    .disabled(!any)
                    .on_click(cx.listener(|this, _, window, cx| this.next_hit(-1, window, cx))),
            )
            .child(
                IconButton::new("find-next", IconName::ChevronDown)
                    .tooltip(with_hint(t!("action.find_next"), &FindNext, cx))
                    .disabled(!any)
                    .on_click(cx.listener(|this, _, window, cx| this.next_hit(1, window, cx))),
            )
            .child(
                IconButton::new("find-close", IconName::X)
                    .tooltip(with_hint(t!("action.close"), &Dismiss, cx))
                    .on_click(cx.listener(|this, _, window, cx| this.close_find(window, cx))),
            )
    }

    pub(super) fn explain(&self, error: &PatternError) -> String {
        match error {
            PatternError::NotInEncoding(char) => {
                let encoding = self
                    .document()
                    .map(|document| document.encoding.full_name())
                    .unwrap_or_default();
                t!("find.not_in_encoding", encoding = encoding, char = char)
            }
            PatternError::NotHex => t!("find.not_hex"),
            PatternError::NotNumber => t!("find.not_number"),
        }
        .into_owned()
    }

    /// `3 of 137`, or how far the search is.
    fn place_text(&self, search: &Search) -> String {
        if let Some(failure) = &search.failure {
            return failure.clone();
        }
        if !search.done {
            let len = self.document().map_or(1, |document| document.len().max(1));
            let share = search.running.0.done() as f64 / len as f64;
            return t!("find.running", share = format::percent(share)).into_owned();
        }
        match search.current {
            _ if search.found.hits.is_empty() => t!("find.none").into_owned(),
            Some(current) => t!(
                "find.place",
                index = format_integer(current as u64 + 1),
                count = count(&search.found)
            )
            .into_owned(),
            None => count(&search.found),
        }
    }

    pub(super) fn render_results(&self, cx: &mut Context<Self>) -> AnyElement {
        let palette = cx.palette();
        let Some(search) = self
            .document()
            .and_then(|document| document.search.as_ref())
        else {
            return div().into_any_element();
        };
        let list = uniform_list(
            "results",
            search.found.hits.len(),
            cx.processor(|view, range: Range<usize>, _, cx| {
                range
                    .filter_map(|index| view.render_hit(index, cx))
                    .collect()
            }),
        )
        .track_scroll(&self.find.scroll)
        .size_full();
        panel(&palette)
            .id("results-panel")
            .child(
                panel_header(&palette)
                    .pr(px(PANEL_PADDING))
                    .child(panel_title(t!("find.results").into_owned()))
                    .when(search.done, |header| {
                        header.child(
                            div()
                                .text_size(px(12.0))
                                .text_color(palette.fg_muted)
                                .child(count(&search.found)),
                        )
                    }),
            )
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .py(px(6.0))
                    .child(list)
                    .child(list_overlay(
                        &self.find.scroll,
                        "results-scrollbar",
                        &palette,
                    )),
            )
            .into_any_element()
    }

    fn render_hit(&self, index: usize, cx: &mut Context<Self>) -> Option<AnyElement> {
        let palette = cx.palette();
        let colors = palette.bytes(self.settings.color_theme);
        let document = self.document()?;
        let search = document.search.as_ref()?;
        let hit = search.found.hits.get(index)?;
        let text = Text {
            encoding: document.encoding,
            bytes: &hit.context,
            offset: hit.offset - hit.before as u64,
        };
        let end = hit.before + search.needle.len();
        let on = search.current == Some(index);
        let (hover, pressed) = (palette.hover, palette.pressed);
        // Its height is fixed by the list: the row inside leaves the margins.
        Some(
            div()
                .h(px(RESULT_HEIGHT))
                .pl(px(6.0))
                .pr(px(SCROLLBAR_GUTTER))
                .child(
                    h_flex()
                        .id(("result", index))
                        .size_full()
                        .px(px(8.0))
                        .gap(px(14.0))
                        .rounded(px(RADIUS_SM))
                        .cursor_pointer()
                        .font_family(cx.theme().mono_font_family.clone())
                        .text_size(px(12.5))
                        .whitespace_nowrap()
                        .map(|row| match on {
                            true => row.bg(palette.accent_subtle),
                            false => row
                                .hover(move |style| style.bg(hover))
                                .active(move |style| style.bg(pressed)),
                        })
                        .child(
                            div()
                                .flex_none()
                                .text_color(palette.fg_muted)
                                .child(copy::offset(hit.offset, self.settings.uppercase)),
                        )
                        .child(
                            h_flex()
                                .flex_1()
                                .min_w_0()
                                .overflow_hidden()
                                .child(text.flowing(0..hit.before))
                                .child(
                                    div()
                                        .rounded(px(3.0))
                                        .bg(colors.hit)
                                        .child(text.flowing(hit.before..end)),
                                )
                                .child(text.flowing(end..hit.context.len())),
                        )
                        .on_click(cx.listener(move |view, _, _, cx| view.show_hit(index, cx))),
                )
                .into_any_element(),
        )
    }
}

/// How many results, with a sign when there are more than the ones kept.
fn count(found: &Found) -> String {
    let count = format_integer(found.hits.len() as u64);
    match found.more {
        true => format!("{count}+"),
        false => count,
    }
}
