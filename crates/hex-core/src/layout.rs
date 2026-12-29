//! Where each byte goes on screen: rows of bytes or records, and what part of them is visible. The
//! rows are `f64`, because the pixels of a file of some gigabytes do not fit in an `f32`.

/// How the bytes are split in rows.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Layout {
    pub len: u64,
    /// The bytes of each row, or of each record.
    pub per_row: u64,
    /// How many rows fit in the window, with the part of the last one.
    pub visible: f64,
}

impl Layout {
    pub fn rows(&self) -> u64 {
        self.len.div_ceil(self.per_row)
    }

    /// The last row that can be the first on screen.
    pub fn last_top(&self) -> f64 {
        (self.rows() as f64 - self.visible).max(0.0)
    }

    pub fn clamp(&self, top: f64) -> f64 {
        top.clamp(0.0, self.last_top())
    }

    /// The offsets of the rows on screen, even in part.
    pub fn range(&self, top: f64) -> std::ops::Range<u64> {
        let first = top.max(0.0).floor() as u64;
        let last = (top.max(0.0) + self.visible).ceil() as u64;
        let at = |row: u64| row.saturating_mul(self.per_row).min(self.len);
        at(first)..at(last)
    }

    /// The top that shows the row of `offset`, moving as little as possible.
    pub fn reveal(&self, top: f64, offset: u64) -> f64 {
        let row = (offset / self.per_row) as f64;
        let bottom = row + 1.0 - self.visible;
        // A window lower than a row shows its start.
        self.clamp(top.max(bottom).min(row))
    }

    /// The top that shows `offset` with some rows before it, when it is not on screen yet.
    pub fn land(&self, top: f64, offset: u64) -> f64 {
        let row = (offset / self.per_row) as f64;
        match row >= top && row + 1.0 <= top + self.visible {
            true => self.clamp(top),
            false => self.clamp(row - (self.visible / 4.0).floor()),
        }
    }
}

/// A move of the cursor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    Left,
    Right,
    Up,
    Down,
    PageUp,
    PageDown,
    RowStart,
    RowEnd,
    Start,
    End,
}

impl Layout {
    /// Where the cursor goes. It stops at the ends of the file.
    pub fn step(&self, cursor: u64, step: Step) -> u64 {
        let last = self.len.saturating_sub(1);
        let row = self.per_row;
        let page = (self.visible.floor() as u64).max(1).saturating_mul(row);
        let start = cursor - cursor % row;
        // Going up or down keeps the column, so at the ends the cursor does not move.
        let back = |by: u64| {
            let by = by.min(start);
            cursor - by
        };
        let forward = |by: u64| {
            let last_start = last - last % row;
            let by = by.min(last_start.saturating_sub(start));
            (cursor + by).min(last)
        };
        match step {
            Step::Left => cursor.saturating_sub(1),
            Step::Right => (cursor + 1).min(last),
            Step::Up => back(row),
            Step::Down => forward(row),
            Step::PageUp => back(page),
            Step::PageDown => forward(page),
            Step::RowStart => start,
            Step::RowEnd => (start + row - 1).min(last),
            Step::Start => 0,
            Step::End => last,
        }
    }
}

/// The bytes selected, from the first to the last one, both included.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Selection {
    pub anchor: u64,
    pub cursor: u64,
}

impl Selection {
    pub fn at(offset: u64) -> Self {
        Selection {
            anchor: offset,
            cursor: offset,
        }
    }

    pub fn first(&self) -> u64 {
        self.anchor.min(self.cursor)
    }

    pub fn last(&self) -> u64 {
        self.anchor.max(self.cursor)
    }

    /// How many bytes, one at least.
    pub fn count(&self) -> u64 {
        self.last() - self.first() + 1
    }

    /// Whether it is only the cursor.
    pub fn is_single(&self) -> bool {
        self.anchor == self.cursor
    }

    pub fn contains(&self, offset: u64) -> bool {
        (self.first()..=self.last()).contains(&offset)
    }

    /// Inside a file of `len` bytes.
    pub fn within(&self, len: u64) -> Self {
        let last = len.saturating_sub(1);
        Selection {
            anchor: self.anchor.min(last),
            cursor: self.cursor.min(last),
        }
    }
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    fn layout(len: u64) -> Layout {
        Layout {
            len,
            per_row: 16,
            visible: 10.5,
        }
    }

    #[test]
    fn the_visible_part() {
        let file = layout(1000);
        assert_eq!(file.rows(), 63);
        assert_eq!(file.last_top(), 52.5);
        assert_eq!(file.range(0.0), 0..176);
        assert_eq!(file.range(1.6), 16..208);
        assert_eq!(file.range(52.5), 832..1000);
        assert_eq!(layout(0).range(0.0), 0..0);
        assert_eq!(layout(5).clamp(3.0), 0.0);
        let huge = layout(u64::MAX - 5);
        assert_eq!(huge.range(huge.last_top()).end, huge.len);
    }

    #[test]
    fn the_cursor_stays_on_screen() {
        let file = layout(1000);
        assert_eq!(file.reveal(0.0, 5), 0.0);
        assert_eq!(file.reveal(0.0, 160), 0.5, "the row that shows in part");
        assert_eq!(file.reveal(20.0, 16), 1.0);
        assert_eq!(file.land(0.0, 20), 0.0);
        assert_eq!(file.land(0.0, 480), 28.0);
        assert_eq!(file.land(0.0, 999), 52.5);
    }

    #[test]
    fn moves_keep_the_column() {
        let file = layout(40);
        let step = |cursor, step| file.step(cursor, step);
        assert_eq!(step(5, Step::Up), 5);
        assert_eq!(step(21, Step::Up), 5);
        assert_eq!(step(5, Step::Down), 21);
        // The last row is shorter.
        assert_eq!(step(30, Step::Down), 39);
        assert_eq!(step(35, Step::Down), 35);
        assert_eq!(step(21, Step::PageUp), 5);
        assert_eq!(step(5, Step::PageDown), 37);
        assert_eq!(step(39, Step::Right), 39);
        assert_eq!(step(0, Step::Left), 0);
        assert_eq!(step(21, Step::RowStart), 16);
        assert_eq!(step(37, Step::RowEnd), 39);
        assert_eq!(step(5, Step::End), 39);
        let empty = layout(0);
        assert_eq!(empty.step(0, Step::Down), 0);
        assert_eq!(empty.step(0, Step::End), 0);
    }

    #[test]
    fn a_selection_goes_both_ways() {
        let back = Selection {
            anchor: 9,
            cursor: 4,
        };
        assert_eq!((back.first(), back.last(), back.count()), (4, 9, 6));
        assert!(back.contains(4) && back.contains(9) && !back.contains(10));
        assert!(Selection::at(3).is_single());
        assert_eq!(
            back.within(6),
            Selection {
                anchor: 5,
                cursor: 4
            }
        );
        assert_eq!(back.within(0), Selection::at(0));
    }
}
