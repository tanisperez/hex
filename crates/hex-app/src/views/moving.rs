//! The cursor, the selection and the scroll: the keys, the pointer and the wheel.

use std::time::Duration;

use gpui_kit::component::ActiveTheme as _;
use gpui_kit::*;
use hex_core::layout::{Layout, Selection, Step};

use crate::state::geometry::{HexGeometry, RecordGeometry, Side};
use crate::state::settings::{HEX_FONT_SIZE_RANGE, OffsetStyle, Settings};

use crate::theme::metrics::SCROLLBAR_GUTTER;

use super::paint::Geometry;
use super::root::{AppView, Drag};

/// How often the bytes move while the pointer selects out of them, and how much for each row that
/// it is away.
const SCROLL_EVERY: Duration = Duration::from_millis(40);
const SCROLL_SHARE: f64 = 0.5;
/// How long the size waits to be saved.
const SAVE_AFTER: Duration = Duration::from_millis(500);
/// The width of the bytes before they are on screen for the first time.
const FIRST_WIDTH: f32 = 864.0;
/// How many digits an offset has at least.
const MIN_DIGITS: usize = 8;
const MIN_RECORD_DIGITS: usize = 6;

impl AppView {
    /// Keeps the width of a character, which places every byte.
    pub(super) fn measure(&mut self, window: &Window, cx: &App) {
        let size = px(self.settings.hex_font_size);
        let text = window.text_system();
        let id = text.resolve_font(&font(cx.theme().mono_font_family.clone()));
        self.char_width = text
            .advance(id, size, '0')
            .map_or(f32::from(size) * 0.6, |advance| f32::from(advance.width));
    }

    /// Where the bytes of the file on screen go. `None` without bytes.
    pub(super) fn geometry(&self) -> Option<(Geometry, Layout)> {
        let document = self.document().filter(|document| document.shows_bytes())?;
        let area = self.area.get().size;
        let (char, font) = (self.char_width, self.settings.hex_font_size);
        let len = document.len();
        let geometry = match document.records {
            true => {
                let count = len.div_ceil(document.record_length);
                Geometry::Records(RecordGeometry {
                    char,
                    font,
                    digits: count.to_string().len().max(MIN_RECORD_DIGITS),
                    per_row: document.record_length,
                })
            }
            false => {
                let digits = match self.settings.offsets {
                    OffsetStyle::Hex => format!("{len:x}").len(),
                    OffsetStyle::Decimal => len.to_string().len(),
                };
                let width = match f32::from(area.width) {
                    0.0 => FIRST_WIDTH,
                    width => width,
                };
                let hex = HexGeometry {
                    char,
                    font,
                    digits: digits.max(MIN_DIGITS),
                    per_row: 16,
                    group: self.settings.grouping.count(),
                };
                Geometry::Hex(hex.fitting(width, self.settings.columns.count()))
            }
        };
        let width = match geometry {
            Geometry::Hex(hex) => hex.width(),
            Geometry::Records(records) => records.bytes_left() + records.bytes_width(),
        };
        // The scrollbar at the bottom does not cover the last row.
        let scrollbar = match width > f32::from(area.width) {
            true => SCROLLBAR_GUTTER,
            false => 0.0,
        };
        let height = (f32::from(area.height) - geometry.top() - scrollbar).max(0.0);
        let layout = Layout {
            len,
            per_row: geometry.per_row(),
            visible: f64::from(height / geometry.row_height()),
            end: document.is_inserting(),
        };
        Some((geometry, layout))
    }

    /// Moves the bytes by some rows.
    pub(super) fn scroll_rows(&mut self, rows: f64, cx: &mut Context<Self>) {
        let Some((_, layout)) = self.geometry() else {
            return;
        };
        if let Some(document) = self.document_mut() {
            let top = layout.clamp(document.top + rows);
            if top != document.top {
                document.top = top;
                cx.notify();
            }
        }
    }

    /// Selects from `anchor` to `cursor` and shows the cursor.
    pub(super) fn select(&mut self, selection: Selection, cx: &mut Context<Self>) {
        self.value_edit = None;
        let Some((geometry, layout)) = self.geometry() else {
            return;
        };
        if let Some(document) = self.document_mut() {
            document.half = None;
            document.selection = selection.within(layout.places());
            document.top = layout.reveal(document.top, document.selection.cursor);
            let (from, to) = across(&geometry, &layout, document.side, selection.cursor);
            document.across.reveal(from, to);
        }
        cx.notify();
    }

    /// Goes to a place of the file, with some rows before it, and selects `len` bytes.
    pub(super) fn go(&mut self, offset: u64, len: u64, cx: &mut Context<Self>) {
        let Some((geometry, layout)) = self.geometry() else {
            return;
        };
        let last = offset + len.max(1) - 1;
        if let Some(document) = self.document_mut() {
            document.top = layout.land(document.top, offset);
            // All of it shows, when it fits.
            if last / layout.per_row == offset / layout.per_row {
                let (from, to) = across(&geometry, &layout, document.side, last);
                document.across.reveal(from, to);
            }
        }
        let selection = Selection {
            anchor: last,
            cursor: offset,
        };
        self.select(selection, cx);
    }

    pub(super) fn step(&mut self, step: Step, extend: bool, cx: &mut Context<Self>) {
        let (Some((_, layout)), Some(document)) = (self.geometry(), self.document()) else {
            return;
        };
        let cursor = layout.step(document.selection.cursor, step);
        self.move_cursor(cursor, extend, cx);
    }

    fn move_cursor(&mut self, cursor: u64, extend: bool, cx: &mut Context<Self>) {
        let Some(document) = self.document() else {
            return;
        };
        let anchor = match extend {
            true => document.selection.anchor,
            false => cursor,
        };
        self.select(Selection { anchor, cursor }, cx);
    }

    pub(super) fn select_all(&mut self, cx: &mut Context<Self>) {
        if let Some(document) = self.document_mut()
            && document.has_bytes()
        {
            // The cursor stays at the start, so the view does not jump to the end.
            document.selection = Selection {
                anchor: document.len() - 1,
                cursor: 0,
            };
            cx.notify();
        }
    }

    pub(super) fn unselect(&mut self, cx: &mut Context<Self>) {
        if let Some(document) = self.document_mut() {
            document.selection = Selection::at(document.selection.cursor);
            cx.notify();
        }
    }

    pub(super) fn switch_side(&mut self, cx: &mut Context<Self>) {
        if let Some(document) = self.document_mut() {
            document.side = match document.side {
                Side::Hex => Side::Text,
                Side::Text => Side::Hex,
            };
            let selection = document.selection;
            self.select(selection, cx);
        }
    }

    /// Changes between the bytes and the records, keeping the cursor on screen.
    pub(super) fn show_records(&mut self, records: bool, cx: &mut Context<Self>) {
        let Some(document) = self.document_mut() else {
            return;
        };
        if document.records == records {
            return;
        }
        document.records = records;
        document.across.set_left(0.0);
        self.keep_cursor(cx);
    }

    /// Shows the cursor after the rows have changed.
    pub(super) fn keep_cursor(&mut self, cx: &mut Context<Self>) {
        if let Some((_, layout)) = self.geometry()
            && let Some(document) = self.document_mut()
        {
            document.top = layout.land(-1.0, document.selection.cursor);
            document.per_row = layout.per_row;
        }
        cx.notify();
    }

    /// The byte at a place of the window, and its side. Out of the bytes it is the nearest one.
    fn byte_at(&self, place: Point<Pixels>) -> Option<(u64, Side)> {
        let (geometry, layout) = self.geometry()?;
        let document = self.document()?;
        let area = self.area.get();
        let x = f32::from(place.x - area.left()) + document.across.left();
        let y = f32::from(place.y - area.top()) - geometry.top();
        let row = (document.top + f64::from(y / geometry.row_height())).max(0.0) as u64;
        let row = row.min(layout.rows().saturating_sub(1));
        let (column, side) = match geometry {
            Geometry::Hex(hex) => hex.column_at(x),
            Geometry::Records(records) => (records.column_at(x), document.side),
        };
        Some((
            (row * layout.per_row + column).min(layout.places() - 1),
            side,
        ))
    }

    /// Where the byte of the cursor is in the window.
    pub(super) fn cursor_bounds(&self) -> Option<Bounds<Pixels>> {
        let (geometry, layout) = self.geometry()?;
        let document = self.document()?;
        let cursor = document.selection.cursor;
        let (from, to) = across(&geometry, &layout, document.side, cursor);
        let left = match geometry {
            Geometry::Hex(_) => 0.0,
            Geometry::Records(records) => records.bytes_left(),
        };
        let row = (cursor / layout.per_row) as f64 - document.top;
        let down = geometry.top() + row as f32 * geometry.row_height();
        Some(Bounds::new(
            self.area.get().origin + point(px(left + from - document.across.left()), px(down)),
            size(px(to - from), px(geometry.row_height())),
        ))
    }

    pub(super) fn press(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.focus.focus(window, cx);
        let Some((offset, side)) = self.byte_at(event.position) else {
            return;
        };
        let right = event.button == MouseButton::Right;
        if let Some(document) = self.document_mut() {
            document.side = side;
            // The menu is about the selection when it opens on it.
            if right && document.selection.contains(offset) {
                cx.notify();
                return;
            }
        }
        self.move_cursor(offset, event.modifiers.shift && !right, cx);
        if !right {
            self.drag = Some(Drag::Select);
        }
    }

    pub(super) fn drag_to(&mut self, place: Point<Pixels>, cx: &mut Context<Self>) {
        self.pointer = place;
        match self.drag {
            None => {}
            Some(Drag::Map(taken)) => self.drag_map(place, taken, cx),
            Some(Drag::Select) => {
                self.extend_to_pointer(cx);
                if self.rows_out() == 0.0 {
                    self.auto_scroll = None;
                } else if self.auto_scroll.is_none() {
                    self.auto_scroll = Some(cx.spawn(async move |this, cx| {
                        loop {
                            cx.background_executor().timer(SCROLL_EVERY).await;
                            let scrolled = this.update(cx, |view, cx| {
                                view.scroll_rows(view.rows_out() * SCROLL_SHARE, cx);
                                view.extend_to_pointer(cx);
                            });
                            if scrolled.is_err() {
                                return;
                            }
                        }
                    }));
                }
            }
        }
    }

    pub(super) fn drop_drag(&mut self, cx: &mut Context<Self>) {
        self.drag = None;
        self.auto_scroll = None;
        cx.notify();
    }

    /// How many rows the pointer is over or under the bytes.
    fn rows_out(&self) -> f64 {
        let (area, y) = (self.area.get(), self.pointer.y);
        let Some((geometry, _)) = self.geometry() else {
            return 0.0;
        };
        let out = match y {
            y if y < area.top() => f32::from(y - area.top()),
            y if y > area.bottom() => f32::from(y - area.bottom()),
            _ => 0.0,
        };
        f64::from(out / geometry.row_height())
    }

    fn extend_to_pointer(&mut self, cx: &mut Context<Self>) {
        let area = self.area.get();
        // The rows out of the area come with the scroll, not at once.
        let inside = point(
            self.pointer.x,
            self.pointer
                .y
                .clamp(area.top(), (area.bottom() - px(1.0)).max(area.top())),
        );
        if let Some((offset, _)) = self.byte_at(inside)
            && self
                .document()
                .is_some_and(|document| document.selection.cursor != offset)
        {
            self.move_cursor(offset, true, cx);
        }
    }

    pub(super) fn turn_wheel(&mut self, event: &ScrollEvent, cx: &mut Context<Self>) {
        let Some((geometry, _)) = self.geometry() else {
            return;
        };
        let height = geometry.row_height();
        // A notch of the wheel is three lines of text, also over the taller records.
        let line = height.min(self.settings.hex_font_size + 8.0);
        let delta = event.delta.pixel_delta(px(line));
        let (x, y) = (f32::from(delta.x), f32::from(delta.y));
        if event.modifiers.control {
            self.wheel += y / line;
            let steps = self.wheel.trunc();
            if steps != 0.0 {
                self.wheel -= steps;
                self.change_size(steps.signum(), cx);
            }
            return;
        }
        let (x, y) = match event.modifiers.shift && x == 0.0 {
            true => (y, 0.0),
            false => (x, y),
        };
        if x != 0.0
            && let Some(document) = self.document()
        {
            document.across.set_left(document.across.left() - x);
            cx.notify();
        }
        if y != 0.0 {
            self.scroll_rows(f64::from(-y / height), cx);
        }
    }

    pub(super) fn change_size(&mut self, by: f32, cx: &mut Context<Self>) {
        self.set_size(self.settings.hex_font_size + by, cx);
    }

    pub(super) fn reset_size(&mut self, cx: &mut Context<Self>) {
        self.set_size(Settings::default().hex_font_size, cx);
    }

    /// Changes the size of the bytes.
    fn set_size(&mut self, size: f32, cx: &mut Context<Self>) {
        let size = size.clamp(*HEX_FONT_SIZE_RANGE.start(), *HEX_FONT_SIZE_RANGE.end());
        if size == self.settings.hex_font_size {
            return;
        }
        self.settings.hex_font_size = size;
        self.size_saving = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(SAVE_AFTER).await;
            let _ = this.update(cx, |view, cx| view.save_settings(cx));
        }));
        cx.notify();
    }
}

/// Where a byte starts and ends in its row, as the horizontal scroll measures it.
fn across(geometry: &Geometry, layout: &Layout, side: Side, offset: u64) -> (f32, f32) {
    let column = offset % layout.per_row;
    match (geometry, side) {
        (Geometry::Hex(hex), Side::Hex) => {
            let left = hex.byte_x(column);
            // The first bytes show their offset too.
            let from = if column == 0 { 0.0 } else { left };
            (from, left + hex.byte_width())
        }
        (Geometry::Hex(hex), Side::Text) => {
            let left = hex.text_x(column);
            (left, left + hex.text_width())
        }
        (Geometry::Records(records), _) => {
            let left = records.byte_x(column) - records.bytes_left();
            (left, left + records.byte_width())
        }
    }
}
