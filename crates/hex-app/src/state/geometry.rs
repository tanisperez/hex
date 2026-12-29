//! Where each byte is drawn, in pixels from the corner of the view, and which byte is under the
//! pointer. Everything follows the width of a character of the monospace font.

/// The space at the left of the offsets.
const PADDING_LEFT: f32 = 24.0;
/// The space after the text, and over the first row of bytes.
const PADDING_RIGHT: f32 = 8.0;
const PADDING_TOP: f32 = 4.0;
/// The space after the offsets, around the digits of a byte, between two groups and before the text.
const OFFSET_GAP: f32 = 19.0;
const BYTE_GAP: f32 = 12.0;
const GROUP_GAP: f32 = 16.0;
const TEXT_GAP: f32 = 42.0;
const TEXT_SPACING: f32 = 1.6;
/// What a row is taller than its letter.
const ROW_EXTRA: f32 = 8.0;
/// The same for the three lines of a record, and the space over and under them.
const LINE_EXTRA: f32 = 3.0;
const RECORD_TOP: f32 = 7.0;
const RECORD_BOTTOM: f32 = 4.0;
const RECORD_SPACING: f32 = 3.6;
/// The bytes of a row are always a multiple of this one.
pub const STEP: u64 = 8;
/// The most bytes in a row when they are as many as fit.
const MAX_COLUMNS: u64 = 64;

/// The two sides of a row of bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Side {
    #[default]
    Hex,
    Text,
}

/// The view of the bytes: the offset, the bytes in groups and their text.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HexGeometry {
    /// The width of a character.
    pub char: f32,
    /// The size of the font.
    pub font: f32,
    /// The digits of the longest offset.
    pub digits: usize,
    pub per_row: u64,
    /// The bytes of each group. `None` for no groups.
    pub group: Option<u64>,
}

impl HexGeometry {
    pub fn row_height(&self) -> f32 {
        (self.font + ROW_EXTRA).round()
    }

    pub fn top(&self) -> f32 {
        PADDING_TOP
    }

    pub fn offset_x(&self) -> f32 {
        PADDING_LEFT
    }

    /// The width of the place of a byte, its digits and the space around them.
    pub fn byte_width(&self) -> f32 {
        (self.char * 2.0 + BYTE_GAP).round()
    }

    pub fn text_width(&self) -> f32 {
        (self.char + TEXT_SPACING).round()
    }

    /// The left of the place of a byte.
    pub fn byte_x(&self, column: u64) -> f32 {
        let groups = self.group.map_or(0, |group| column / group);
        PADDING_LEFT
            + (self.char * self.digits as f32 + OFFSET_GAP).round()
            + column as f32 * self.byte_width()
            + groups as f32 * GROUP_GAP
    }

    /// The left of the place of its character.
    pub fn text_x(&self, column: u64) -> f32 {
        self.byte_x(self.per_row - 1)
            + self.byte_width()
            + TEXT_GAP
            + column as f32 * self.text_width()
    }

    /// The left of the digits of a byte, in the middle of its place.
    pub fn digits_x(&self, column: u64) -> f32 {
        self.byte_x(column) + ((self.byte_width() - self.char * 2.0) / 2.0).round()
    }

    pub fn char_x(&self, column: u64) -> f32 {
        self.text_x(column) + (self.text_width() - self.char) / 2.0
    }

    pub fn width(&self) -> f32 {
        self.text_x(self.per_row) + PADDING_RIGHT
    }

    /// The same view with as many bytes in a row as fit in `width`, up to `most`, and never less
    /// than a step.
    pub fn fitting(mut self, width: f32, most: Option<u64>) -> Self {
        let mut columns = most.unwrap_or(MAX_COLUMNS);
        loop {
            self.per_row = columns.max(STEP);
            if columns <= STEP || self.width() <= width {
                return self;
            }
            columns -= STEP;
        }
    }

    /// The column nearest to `x`, and its side.
    pub fn column_at(&self, x: f32) -> (u64, Side) {
        let last = self.per_row - 1;
        let middle = self.text_x(0) - TEXT_GAP / 2.0;
        if x >= middle {
            let column = ((x - self.text_x(0)) / self.text_width()).max(0.0) as u64;
            return (column.min(last), Side::Text);
        }
        let column = (0..=last)
            .rev()
            .find(|column| self.byte_x(*column) <= x)
            .unwrap_or(0);
        (column, Side::Hex)
    }
}

/// The view of the records: the number of each one and its bytes in three lines, the character and
/// the two digits one under the other.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RecordGeometry {
    pub char: f32,
    pub font: f32,
    /// The digits of the last number.
    pub digits: usize,
    pub per_row: u64,
}

impl RecordGeometry {
    pub fn line_height(&self) -> f32 {
        (self.font + LINE_EXTRA).round()
    }

    pub fn row_height(&self) -> f32 {
        RECORD_TOP + self.line_height() * 3.0 + RECORD_BOTTOM
    }

    /// The top of the first line, from the top of its record.
    pub fn line_top(&self) -> f32 {
        RECORD_TOP
    }

    pub fn number_x(&self) -> f32 {
        PADDING_LEFT
    }

    pub fn byte_width(&self) -> f32 {
        self.char + RECORD_SPACING
    }

    /// Where the bytes start. They move under this place when the record does not fit.
    pub fn bytes_left(&self) -> f32 {
        PADDING_LEFT + (self.char * self.digits.max(8) as f32 + OFFSET_GAP).round()
    }

    pub fn byte_x(&self, column: u64) -> f32 {
        self.bytes_left() + column as f32 * self.byte_width()
    }

    /// The width of the bytes of a record.
    pub fn bytes_width(&self) -> f32 {
        self.per_row as f32 * self.byte_width() + PADDING_RIGHT
    }

    pub fn column_at(&self, x: f32) -> u64 {
        let column = ((x - self.bytes_left()) / self.byte_width()).max(0.0) as u64;
        column.min(self.per_row - 1)
    }
}

/// The ruler over the records: a digit every ten columns and a cross in the middle.
pub fn ruler(columns: std::ops::Range<u64>) -> String {
    columns
        .map(|column| match (column + 1) % 10 {
            0 => char::from(b'0' + ((column + 1) / 10 % 10) as u8),
            5 => '+',
            _ => '-',
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    const HEX: HexGeometry = HexGeometry {
        char: 8.4,
        font: 14.0,
        digits: 8,
        per_row: 16,
        group: Some(8),
    };

    #[test]
    fn the_sizes_of_the_design() {
        assert_eq!(HEX.row_height(), 22.0);
        assert_eq!(HEX.byte_width(), 29.0);
        assert_eq!(HEX.text_width(), 10.0);
        assert_eq!(HEX.byte_x(0), 110.0);
        assert_eq!(HEX.byte_x(8), 110.0 + 8.0 * 29.0 + 16.0);
        let records = RecordGeometry {
            char: 8.4,
            font: 14.0,
            digits: 6,
            per_row: 80,
        };
        assert_eq!(records.row_height(), 62.0);
        assert_eq!(records.byte_x(0), 110.0);
        assert_eq!(records.column_at(110.0 + 12.0 * 51.0 + 3.0), 51);
        assert_eq!(records.column_at(0.0), 0);
        assert_eq!(records.column_at(9000.0), 79);
    }

    #[test]
    fn the_byte_under_the_pointer() {
        for column in 0..16 {
            let middle = HEX.byte_x(column) + 10.0;
            assert_eq!(HEX.column_at(middle), (column, Side::Hex));
            let middle = HEX.text_x(column) + 5.0;
            assert_eq!(HEX.column_at(middle), (column, Side::Text));
        }
        assert_eq!(HEX.column_at(0.0), (0, Side::Hex));
        assert_eq!(HEX.column_at(5000.0), (15, Side::Text));
        // Between two groups it is the byte before.
        assert_eq!(HEX.column_at(HEX.byte_x(8) - 2.0).0, 7);
    }

    #[test]
    fn a_narrow_window_has_fewer_columns() {
        let columns = |width, most| HEX.fitting(width, most).per_row;
        assert_eq!(columns(870.0, Some(16)), 16);
        assert_eq!(columns(600.0, Some(16)), 8);
        assert_eq!(columns(100.0, Some(16)), 8, "never less");
        assert_eq!(columns(1200.0, None), 24);
        assert_eq!(columns(9000.0, None), 64);
        assert!(HEX.fitting(1200.0, None).width() <= 1200.0);
    }

    #[test]
    fn a_ruler_like_the_one_of_ispf() {
        assert_eq!(ruler(0..20), "----+----1----+----2");
        assert_eq!(ruler(95..101), "----0-");
    }
}
