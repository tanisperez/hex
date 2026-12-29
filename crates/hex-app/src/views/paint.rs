//! Painting the bytes. Only the rows on screen are drawn, and each different character is shaped
//! once in a frame.

use std::collections::HashMap;
use std::ops::Range;

use gpui_kit::*;
use hex_core::layout::{Layout, Selection};
use hex_core::{Class, Encoding, Glyph, Text, copy};

use crate::state::geometry::{HexGeometry, RecordGeometry, Side, ruler};
use crate::state::pages::Piece;
use crate::state::settings::OffsetStyle;
use crate::state::typing::Half;
use crate::theme::{ByteColors, Palette};

/// The corner of what is behind the bytes selected.
const MARK_RADIUS: f32 = 4.0;
/// How much smaller than its place the mark of a byte is, across and down.
const MARK_INSET_X: f32 = 3.0;
const MARK_INSET_Y: f32 = 1.0;
/// The line under the bytes that are not saved, and the one under the digit that is missing.
const CHANGE_LINE: f32 = 2.0;
const HALF_LINE: f32 = 3.0;
/// The cursor between two bytes, when inserting.
const CARET_WIDTH: f32 = 2.0;
/// The digits under each character of a record are softer than it.
const DIGIT_OPACITY: f32 = 0.72;

/// The sizes of the view and the place of each byte.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Geometry {
    Hex(HexGeometry),
    Records(RecordGeometry),
}

impl Geometry {
    pub fn per_row(&self) -> u64 {
        match self {
            Geometry::Hex(hex) => hex.per_row,
            Geometry::Records(records) => records.per_row,
        }
    }

    pub fn row_height(&self) -> f32 {
        match self {
            Geometry::Hex(hex) => hex.row_height(),
            Geometry::Records(records) => records.row_height(),
        }
    }

    /// The space over the first row.
    pub fn top(&self) -> f32 {
        match self {
            Geometry::Hex(hex) => hex.top(),
            Geometry::Records(_) => 0.0,
        }
    }
}

/// What is behind a byte.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Mark {
    #[default]
    None,
    Selected,
    /// The byte of the cursor, in the side that has it.
    Cursor,
    /// The same byte in the other side.
    Mirror,
    /// The byte of the cursor while its second digit is missing.
    Half,
    Hit,
    CurrentHit,
}

/// The places of a search that are near the screen.
#[derive(Debug, Clone, Default)]
pub(super) struct Hits {
    pub ranges: Vec<Range<u64>>,
    pub current: Option<Range<u64>>,
}

/// Everything a frame needs, so it does not read the view while it paints.
pub(super) struct Painter {
    pub geometry: Geometry,
    pub layout: Layout,
    pub top: f64,
    pub left: f32,
    pub piece: Piece,
    pub encoding: Encoding,
    pub selection: Selection,
    pub side: Side,
    pub hits: Hits,
    /// Whether the cursor is between two bytes.
    pub insert: bool,
    pub half: Option<Half>,
    /// What is not saved, in order, of the part on screen.
    pub changed: Vec<Range<u64>>,
    pub colors: ByteColors,
    pub palette: Palette,
    pub font: Font,
    pub font_size: f32,
    pub uppercase: bool,
    pub offsets: OffsetStyle,
    /// Whether each kind of byte has its color.
    pub colored: bool,
}

/// What is shaped once in each frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Shape {
    Byte(u8),
    Digit(u8),
    Char(char),
}

type Shapes = HashMap<(Shape, u32), ShapedLine>;

impl Painter {
    fn line(&self, text: impl Into<SharedString>, color: Hsla, window: &Window) -> ShapedLine {
        let text = text.into();
        let run = TextRun {
            len: text.len(),
            font: self.font.clone(),
            color,
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        window
            .text_system()
            .shape_line(text, px(self.font_size), &[run], None)
    }

    fn shape<'a>(
        &self,
        shape: Shape,
        color: Hsla,
        shapes: &'a mut Shapes,
        window: &Window,
    ) -> &'a ShapedLine {
        let key = (shape, u32::from(Rgba::from(color)));
        shapes.entry(key).or_insert_with(|| {
            let mut text = String::new();
            match shape {
                Shape::Byte(byte) => copy::push_hex(&mut text, byte, self.uppercase),
                Shape::Digit(digit) => {
                    copy::push_hex(&mut text, digit, self.uppercase);
                    text.remove(0);
                }
                Shape::Char(char) => text.push(char),
            }
            self.line(text, color, window)
        })
    }

    fn mark(&self, offset: u64, side: Side) -> Mark {
        let current = self.hits.current.as_ref();
        if current.is_some_and(|range| range.contains(&offset)) {
            return Mark::CurrentHit;
        }
        if self.half.is_some_and(|half| half.at == offset) {
            return match side {
                Side::Hex => Mark::Half,
                Side::Text => Mark::Mirror,
            };
        }
        if self.has_caret() && self.selection.contains(offset) {
            return Mark::None;
        }
        if offset == self.selection.cursor {
            return match side == self.side {
                true => Mark::Cursor,
                false => Mark::Mirror,
            };
        }
        if self.selection.contains(offset) {
            return Mark::Selected;
        }
        let ranges = &self.hits.ranges;
        let next = ranges.partition_point(|range| range.end <= offset);
        match ranges
            .get(next)
            .is_some_and(|range| range.contains(&offset))
        {
            true => Mark::Hit,
            false => Mark::None,
        }
    }

    /// Whether the cursor is a line before a byte.
    fn has_caret(&self) -> bool {
        self.insert && self.selection.is_single() && self.half.is_none()
    }

    /// Whether a row has the cursor, even after its last byte.
    fn is_of_cursor(&self, row: &Range<u64>) -> bool {
        self.selection.cursor / self.layout.per_row == row.start / self.layout.per_row
    }

    fn is_changed(&self, offset: u64) -> bool {
        let next = self.changed.partition_point(|range| range.end <= offset);
        let range = self.changed.get(next);
        range.is_some_and(|range| range.contains(&offset))
    }

    fn color(&self, offset: u64, class: Class, mark: Mark) -> Hsla {
        match mark {
            Mark::Cursor => self.palette.accent_fg,
            Mark::CurrentHit => self.colors.current_hit_fg,
            Mark::Half => self.palette.fg,
            _ if self.is_changed(offset) => self.palette.fg,
            _ if self.colored => self.colors.of(class),
            _ => self.colors.text,
        }
    }

    fn paint_mark(&self, mark: Mark, bounds: Bounds<Pixels>, window: &mut Window) {
        let color = match mark {
            Mark::None => return,
            Mark::Selected | Mark::Mirror | Mark::Half => self.colors.selection,
            Mark::Cursor => self.palette.accent,
            Mark::Hit => self.colors.hit,
            Mark::CurrentHit => self.colors.current_hit,
        };
        let mut quad = fill(bounds, color).corner_radii(px(MARK_RADIUS));
        if mark == Mark::Mirror {
            quad = quad
                .border_widths(px(1.0))
                .border_color(self.palette.accent);
        }
        window.paint_quad(quad);
        if mark == Mark::Half {
            // Under the digit that is missing.
            let line = Bounds::from_corners(
                point(bounds.center().x, bounds.bottom() - px(HALF_LINE)),
                bounds.bottom_right(),
            );
            window.paint_quad(fill(line, self.palette.accent));
        }
    }

    /// The marks of a row and of what is not saved in it, and the cursor when it is a line.
    fn paint_marks(
        &self,
        row: Range<u64>,
        side: Side,
        group: Option<u64>,
        place: impl Fn(u64) -> (f32, f32) + Copy,
        y: Range<f32>,
        window: &mut Window,
    ) {
        let changed = |offset| self.is_changed(offset);
        let line = y.end - CHANGE_LINE..y.end;
        if !self.changed.is_empty() {
            let mut paint = |bounds: Bounds<Pixels>, _: bool| {
                let quad = fill(bounds, self.palette.success_subtle);
                window.paint_quad(quad.corner_radii(px(MARK_RADIUS)));
            };
            runs(row.clone(), group, place, y.clone(), changed, &mut paint);
        }
        let mut paint = |bounds, mark| self.paint_mark(mark, bounds, window);
        let mark = |offset| self.mark(offset, side);
        runs(row.clone(), group, place, y.clone(), mark, &mut paint);
        if !self.changed.is_empty() {
            let mut paint = |bounds: Bounds<Pixels>, _: bool| {
                // Inside the round corners.
                let inside = bounds.inset(px(1.0)).left()..bounds.inset(px(1.0)).right();
                let line = Bounds::from_corners(
                    point(inside.start, bounds.top()),
                    point(inside.end, bounds.bottom()),
                );
                let quad = fill(line, self.palette.success);
                window.paint_quad(quad.corner_radii(px(CHANGE_LINE / 2.0)));
            };
            runs(row.clone(), group, place, line, changed, &mut paint);
        }
        let cursor = self.selection.cursor;
        if self.has_caret() && (row.start..=row.end).contains(&cursor) {
            let column = cursor - row.start;
            // At the end of a row it is at the start of the next one.
            if column < self.layout.per_row {
                self.paint_caret(place(column).0, side, y, window);
            }
        }
    }

    fn paint_caret(&self, x: f32, side: Side, y: Range<f32>, window: &mut Window) {
        let bounds = Bounds::from_corners(
            point(px(x - CARET_WIDTH), px(y.start)),
            point(px(x), px(y.end)),
        );
        let color = match side == self.side {
            true => self.palette.accent,
            false => self.palette.fg_muted,
        };
        window.paint_quad(fill(bounds, color));
    }

    /// The offset of a row, as the settings ask.
    fn offset_text(&self, offset: u64, digits: usize) -> String {
        match self.offsets {
            OffsetStyle::Hex => {
                let text = copy::offset(offset, self.uppercase);
                format!("{text:0>digits$}")
            }
            OffsetStyle::Decimal => format!("{offset:0digits$}"),
        }
    }

    pub fn paint(&self, area: Bounds<Pixels>, window: &mut Window, cx: &mut App) {
        let mut shapes = Shapes::new();
        let rows = self.layout.range(self.top);
        let first = rows.start / self.layout.per_row;
        let height = self.geometry.row_height();
        // A row can have only the place after the last byte.
        let last = (self.top + self.layout.visible).ceil() as u64;
        for row in first..last.min(self.layout.rows()) {
            let start = row * self.layout.per_row;
            let end = (start + self.layout.per_row).min(self.layout.len);
            // In f64: the number of the row can be larger than what an f32 counts.
            let down = (row as f64 - self.top) * f64::from(height);
            let y = f32::from(area.top()) + self.geometry.top() + down as f32;
            match self.geometry {
                Geometry::Hex(hex) => {
                    self.paint_bytes(hex, start..end, y, area, &mut shapes, window, cx)
                }
                Geometry::Records(records) => {
                    self.paint_record(records, row, start..end, y, area, &mut shapes, window, cx)
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn paint_bytes(
        &self,
        hex: HexGeometry,
        row: Range<u64>,
        y: f32,
        area: Bounds<Pixels>,
        shapes: &mut Shapes,
        window: &mut Window,
        cx: &mut App,
    ) {
        let height = hex.row_height();
        let origin = f32::from(area.left()) - self.left;
        let here = self.is_of_cursor(&row);
        let color = match here {
            true => self.palette.fg,
            false => self.colors.dim,
        };
        let label = self.line(self.offset_text(row.start, hex.digits), color, window);
        let at = point(px(origin + hex.offset_x()), px(y));
        paint_line(&label, at, height, window, cx);

        let marks = y + MARK_INSET_Y..y + height - MARK_INSET_Y;
        let byte = |column| {
            let left = origin + hex.byte_x(column);
            (left + MARK_INSET_X, left + hex.byte_width() - MARK_INSET_X)
        };
        let text = |column| {
            let left = origin + hex.text_x(column);
            (left, left + hex.text_width())
        };
        self.paint_marks(
            row.clone(),
            Side::Hex,
            hex.group,
            byte,
            marks.clone(),
            window,
        );
        self.paint_marks(row.clone(), Side::Text, None, text, marks, window);

        let bytes = self.text();
        for offset in row.clone() {
            // What is not read yet stays empty.
            let Some(index) = self.piece.index(offset) else {
                continue;
            };
            let column = offset - row.start;
            let (glyph, class) = bytes.cell(index);
            let color = self.color(offset, class, self.mark(offset, Side::Hex));
            let at = point(px(origin + hex.digits_x(column)), px(y));
            let shape = Shape::Byte(bytes.bytes[index]);
            let shaped = self.shape(shape, color, shapes, window);
            paint_line(shaped, at, height, window, cx);
            if let Some(char) = char_of(glyph) {
                let color = self.color(offset, class, self.mark(offset, Side::Text));
                let at = point(px(origin + hex.char_x(column)), px(y));
                let shaped = self.shape(Shape::Char(char), color, shapes, window);
                paint_line(shaped, at, height, window, cx);
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn paint_record(
        &self,
        records: RecordGeometry,
        number: u64,
        row: Range<u64>,
        y: f32,
        area: Bounds<Pixels>,
        shapes: &mut Shapes,
        window: &mut Window,
        cx: &mut App,
    ) {
        let line = records.line_height();
        let y = y + records.line_top();
        let color = match self.is_of_cursor(&row) {
            true => self.palette.fg,
            false => self.colors.dim,
        };
        let digits = records.digits;
        let label = self.line(format!("{:0digits$}", number + 1), color, window);
        let at = point(area.left() + px(records.number_x()), px(y));
        paint_line(&label, at, line, window, cx);

        // The bytes go under the numbers when they move.
        let bytes_area = Bounds::from_corners(
            point(area.left() + px(records.bytes_left()), area.top()),
            area.bottom_right(),
        );
        let origin = f32::from(area.left()) - self.left;
        let seen = {
            let width = records.byte_width();
            let from = (self.left / width).floor() as u64;
            let count = (f32::from(bytes_area.size.width) / width).ceil() as u64 + 1;
            // A record can have thousands of bytes: only the ones on screen are painted.
            (row.start + from).min(row.end)..(row.start + from + count).min(row.end)
        };
        window.with_content_mask(Some(ContentMask { bounds: bytes_area }), |window| {
            let shift = seen.start - row.start;
            let place = |column| {
                let left = origin + records.byte_x(column + shift);
                let inset = (records.byte_width() - records.char) / 2.0;
                (left - inset, left + records.byte_width() - inset)
            };
            let marks = y..y + line * 3.0;
            self.paint_marks(seen.clone(), Side::Text, None, place, marks, window);
            let bytes = self.text();
            for offset in seen.clone() {
                let Some(index) = self.piece.index(offset) else {
                    continue;
                };
                let (glyph, class) = bytes.cell(index);
                let color = self.color(offset, class, self.mark(offset, Side::Text));
                let x = px(origin + records.byte_x(offset - row.start));
                if let Some(char) = char_of(glyph) {
                    let shaped = self.shape(Shape::Char(char), color, shapes, window);
                    paint_line(shaped, point(x, px(y)), line, window, cx);
                }
                let byte = bytes.bytes[index];
                let color = color.opacity(DIGIT_OPACITY);
                for (place, digit) in [(1.0, byte >> 4), (2.0, byte & 0x0f)] {
                    let at = point(x, px(y + line * place));
                    let shaped = self.shape(Shape::Digit(digit), color, shapes, window);
                    paint_line(shaped, at, line, window, cx);
                }
            }
        });
    }

    fn text(&self) -> Text<'_> {
        Text {
            encoding: self.encoding,
            bytes: &self.piece.bytes,
            offset: self.piece.offset,
        }
    }

    /// The numbers of the columns, or the ruler of the records.
    pub fn paint_header(&self, area: Bounds<Pixels>, window: &mut Window, cx: &mut App) {
        let height = f32::from(area.size.height);
        let origin = f32::from(area.left()) - self.left;
        let column = self.selection.cursor % self.layout.per_row;
        match self.geometry {
            Geometry::Hex(hex) => {
                let mut shapes = Shapes::new();
                for place in 0..hex.per_row {
                    let color = match place == column && self.layout.places() > 0 {
                        true => self.palette.fg,
                        false => self.palette.fg_muted,
                    };
                    let at = point(px(origin + hex.digits_x(place)), area.top());
                    let shape = Shape::Byte(place as u8);
                    let shaped = self.shape(shape, color, &mut shapes, window);
                    paint_line(shaped, at, height, window, cx);
                }
            }
            Geometry::Records(records) => {
                let bounds = Bounds::from_corners(
                    point(area.left() + px(records.bytes_left()), area.top()),
                    area.bottom_right(),
                );
                let width = records.byte_width();
                let from = ((self.left / width).floor() as u64).min(records.per_row);
                let count = (f32::from(bounds.size.width) / width).ceil() as u64 + 1;
                let to = (from + count).min(records.per_row);
                window.with_content_mask(Some(ContentMask { bounds }), |window| {
                    let mut shapes = Shapes::new();
                    for (place, mark) in (from..to).zip(ruler(from..to).chars()) {
                        let color = match place == column {
                            true => self.palette.fg,
                            false => self.colors.dim,
                        };
                        let at = point(px(origin + records.byte_x(place)), area.top());
                        let shape = Shape::Char(mark);
                        let shaped = self.shape(shape, color, &mut shapes, window);
                        paint_line(shaped, at, height, window, cx);
                    }
                });
            }
        }
    }
}

/// Paints what the bytes of a row have, joined while it is the same and in the same group. `place` is
/// the left and the right of a column, and the default of `T` is nothing to paint.
fn runs<T: Copy + PartialEq + Default>(
    row: Range<u64>,
    group: Option<u64>,
    place: impl Fn(u64) -> (f32, f32),
    y: Range<f32>,
    has: impl Fn(u64) -> T,
    paint: &mut dyn FnMut(Bounds<Pixels>, T),
) {
    let mut run: Option<(T, u64, u64)> = None;
    for offset in row.clone().chain([row.end]) {
        let now = match offset < row.end {
            true => has(offset),
            false => T::default(),
        };
        let column = offset - row.start;
        let splits = group.is_some_and(|group| column.is_multiple_of(group));
        match &mut run {
            Some((last, _, end)) if *last == now && !splits => *end = column,
            run => {
                if let Some((last, from, to)) = run.take()
                    && last != T::default()
                {
                    let bounds = Bounds::from_corners(
                        point(px(place(from).0), px(y.start)),
                        point(px(place(to).1), px(y.end)),
                    );
                    paint(bounds, last);
                }
                *run = Some((now, column, column));
            }
        }
    }
}

/// What to draw for a byte, if anything.
fn char_of(glyph: Glyph) -> Option<char> {
    match glyph {
        Glyph::Char(' ', _) | Glyph::Rest => None,
        Glyph::Char(char, _) => Some(char),
        Glyph::Dot => Some('\u{b7}'),
    }
}

fn paint_line(
    line: &ShapedLine,
    at: Point<Pixels>,
    height: f32,
    window: &mut Window,
    cx: &mut App,
) {
    if let Err(error) = line.paint(at, px(height), TextAlign::Left, None, window, cx) {
        log::trace!("text not painted: {error}");
    }
}
