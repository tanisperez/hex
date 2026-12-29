//! What the keys write: which bytes change and where the cursor goes, in each mode.

use hex_core::layout::Selection;
use hex_core::{Change, Encoding, Span};

use super::settings::{Choice, Filler};

/// What the keys do with the bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Mode {
    /// What is written takes the place of what is there. The size never changes.
    #[default]
    Overwrite,
    /// What is written goes in at the cursor, and the rest moves.
    Insert,
    ReadOnly,
}

impl Choice for Mode {
    const ALL: &'static [(Self, &'static str)] = &[
        (Mode::Overwrite, "overwrite"),
        (Mode::Insert, "insert"),
        (Mode::ReadOnly, "read_only"),
    ];
}

impl Filler {
    /// The bytes that are repeated.
    pub fn bytes(self, encoding: Encoding) -> Vec<u8> {
        match self {
            Filler::Space => encoding.encode(" ").unwrap_or_default(),
            Filler::Zero => vec![0],
        }
    }

    /// `len` bytes of filler from `at`. The space of UTF-16 has two bytes, so it depends on where
    /// it starts.
    pub fn span(self, encoding: Encoding, at: u64, len: u64) -> Option<Span> {
        Span::repeated(&self.bytes(encoding), at, len)
    }
}

/// The first digit of a byte, while the second one is missing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Half {
    pub at: u64,
    pub high: u8,
    /// Whether the byte already has it. It has not when its other half was not in memory.
    pub written: bool,
}

/// A change and where it leaves the cursor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Edit {
    pub change: Change,
    pub selection: Selection,
}

/// Where the keys write.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Target {
    pub insert: bool,
    pub selection: Selection,
    /// How many bytes the file has.
    pub len: u64,
}

impl Target {
    /// The place of the first byte that is written.
    pub fn at(&self) -> u64 {
        self.selection.first().min(self.len)
    }

    /// How many bytes there is room for.
    pub fn room(&self) -> u64 {
        match self.insert {
            true => u64::MAX,
            false => self.len - self.at(),
        }
    }

    /// The bytes that something inserted takes away: the ones selected, when there are several.
    fn replaced(&self) -> u64 {
        let range = self.selection.range(self.len);
        match self.selection.is_single() {
            true => 0,
            false => range.end - range.start,
        }
    }

    /// A place for the cursor.
    fn place(&self, at: u64, len: u64) -> Selection {
        let last = match self.insert {
            true => len,
            false => len.saturating_sub(1),
        };
        Selection::at(at.min(last))
    }

    /// Writes some bytes and leaves the cursor after them. What has no room is left out.
    pub fn write(&self, bytes: &[u8]) -> Option<Edit> {
        let count = self.room().min(bytes.len() as u64);
        self.write_span(Span::new(&bytes[..count as usize])?)
    }

    fn write_span(&self, span: Span) -> Option<Edit> {
        let (at, count) = (self.at(), span.len());
        let removed = match self.insert {
            true => self.replaced(),
            false => count,
        };
        Some(Edit {
            selection: self.place(at + count, self.len - removed + count),
            change: Change::new(at, removed, [span]),
        })
    }

    /// Writes a digit. The first one of a byte sets its high half, and `now` is what the byte was;
    /// the second one sets the other half and goes on. Returns what is left to write.
    pub fn digit(
        &self,
        digit: u8,
        half: Option<Half>,
        now: Option<u8>,
    ) -> (Option<Edit>, Option<Half>) {
        if let Some(half) = half {
            let byte = Span::new(&[half.high << 4 | digit]);
            let edit = Edit {
                change: Change::new(half.at, 1, byte),
                selection: self.place(half.at + 1, self.len),
            };
            return (Some(edit), None);
        }
        let at = self.at();
        if self.room() == 0 {
            return (None, None);
        }
        let half = |written| {
            Some(Half {
                at,
                high: digit,
                written,
            })
        };
        let (removed, low) = match (self.insert, now) {
            (true, _) => (self.replaced(), 0),
            (false, Some(now)) => (1, now & 0x0f),
            (false, None) => return (None, half(false)),
        };
        let edit = Edit {
            change: Change::new(at, removed, Span::new(&[digit << 4 | low])),
            selection: Selection::at(at),
        };
        (Some(edit), half(true))
    }

    /// Takes away the bytes selected, or the one at the cursor, or the one `before` it. Without
    /// inserting they stay as filler.
    pub fn delete(&self, before: bool, filler: impl Fn(u64, u64) -> Option<Span>) -> Option<Edit> {
        let single = self.selection.is_single();
        let range = match before && single {
            true => self.selection.cursor.checked_sub(1)?..self.selection.cursor,
            false => self.selection.range(self.len),
        };
        let count = range.end - range.start;
        if count == 0 {
            return None;
        }
        Some(match self.insert {
            true => Edit {
                change: Change::new(range.start, count, None),
                selection: self.place(range.start, self.len - count),
            },
            false => Edit {
                change: Change::new(range.start, count, filler(range.start, count)),
                selection: match single {
                    true => Selection::at(range.start),
                    false => self.selection,
                },
            },
        })
    }

    /// Puts something in the place of the bytes selected, which stay selected.
    pub fn fill(&self, span: impl FnOnce(u64) -> Option<Span>) -> Option<Edit> {
        let range = self.selection.range(self.len);
        let count = range.end - range.start;
        Some(Edit {
            change: Change::new(range.start, count, [span(count)?]),
            selection: self.selection,
        })
    }

    /// Puts `count` bytes before the cursor, which stays at the first one.
    pub fn insert(&self, span: Span) -> Edit {
        let at = self.at();
        Edit {
            change: Change::new(at, 0, [span]),
            selection: Selection::at(at),
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    fn target(insert: bool, anchor: u64, cursor: u64) -> Target {
        Target {
            insert,
            selection: Selection { anchor, cursor },
            len: 10,
        }
    }

    /// Where, how many bytes go away, the ones that come, and the cursor.
    fn told(edit: Option<Edit>) -> (u64, u64, Vec<u8>, u64) {
        let edit = edit.unwrap();
        let mut bytes = Vec::new();
        for span in &edit.change.added {
            let mut part = vec![0; span.len() as usize];
            span.write(0, &mut part);
            bytes.extend(part);
        }
        let Change { at, removed, .. } = edit.change;
        (at, removed, bytes, edit.selection.cursor)
    }

    fn blanks(at: u64, len: u64) -> Option<Span> {
        Filler::Space.span(Encoding::Ibm1145, at, len)
    }

    #[test]
    fn two_digits_are_a_byte() {
        let (edit, half) = target(false, 3, 3).digit(0xc, None, Some(0x4a));
        assert_eq!(told(edit), (3, 1, vec![0xca], 3));
        let (edit, half) = target(false, 3, 3).digit(5, half, None);
        assert_eq!(told(edit), (3, 1, vec![0xc5], 4));
        assert_eq!(half, None);
        // Inserting, only the first digit adds a byte.
        let (edit, half) = target(true, 10, 10).digit(0xc, None, None);
        assert_eq!(told(edit), (10, 0, vec![0xc0], 10));
        let grown = Target {
            len: 11,
            ..target(true, 10, 10)
        };
        let (edit, _) = grown.digit(5, half, None);
        assert_eq!(told(edit), (10, 1, vec![0xc5], 11));
        // The last byte is the last one that is written over.
        let (_, half) = target(false, 9, 9).digit(1, None, Some(0));
        let (edit, _) = target(false, 9, 9).digit(2, half, None);
        assert_eq!(told(edit), (9, 1, vec![0x12], 9));
    }

    #[test]
    fn a_digit_waits_for_a_byte_that_is_not_in_memory() {
        let (edit, half) = target(false, 3, 8).digit(0xc, None, None);
        assert_eq!(edit, None);
        assert_eq!(
            half,
            Some(Half {
                at: 3,
                high: 0xc,
                written: false
            })
        );
        let (edit, _) = target(false, 3, 8).digit(1, half, None);
        assert_eq!(told(edit), (3, 1, vec![0xc1], 4));
    }

    #[test]
    fn what_is_written_over_a_selection() {
        let text = [1, 2, 3];
        assert_eq!(
            told(target(false, 6, 2).write(&text)),
            (2, 3, vec![1, 2, 3], 5)
        );
        assert_eq!(
            told(target(true, 6, 2).write(&text)),
            (2, 5, vec![1, 2, 3], 5)
        );
        assert_eq!(
            told(target(true, 2, 2).write(&text)),
            (2, 0, vec![1, 2, 3], 5)
        );
        // The size does not change: what has no room is left out.
        assert_eq!(told(target(false, 9, 9).write(&text)), (9, 1, vec![1], 9));
        assert_eq!(target(false, 9, 9).write(&[]), None);
        let (edit, _) = target(true, 2, 6).digit(1, None, None);
        assert_eq!(told(edit), (2, 5, vec![0x10], 2));
    }

    #[test]
    fn deleting() {
        let delete =
            |insert, anchor, cursor, before| target(insert, anchor, cursor).delete(before, blanks);
        assert_eq!(told(delete(false, 3, 3, false)), (3, 1, vec![0x40], 3));
        assert_eq!(told(delete(false, 3, 3, true)), (2, 1, vec![0x40], 2));
        assert_eq!(told(delete(false, 3, 4, true)), (3, 2, vec![0x40; 2], 4));
        assert_eq!(told(delete(true, 3, 3, false)), (3, 1, vec![], 3));
        assert_eq!(told(delete(true, 3, 3, true)), (2, 1, vec![], 2));
        assert_eq!(told(delete(true, 4, 3, true)), (3, 2, vec![], 3));
        assert_eq!(delete(true, 0, 0, true), None);
        assert_eq!(delete(true, 10, 10, false), None, "after the last byte");
        assert_eq!(told(delete(true, 0, 10, false)), (0, 10, vec![], 0));
    }

    #[test]
    fn the_filler_of_two_bytes_starts_where_it_should() {
        let span = |at| Filler::Space.span(Encoding::Utf16Le, at, 3).unwrap();
        let bytes = |span: Span| {
            let mut bytes = vec![0; 3];
            span.write(0, &mut bytes);
            bytes
        };
        assert_eq!(bytes(span(4)), [0x20, 0, 0x20]);
        assert_eq!(bytes(span(5)), [0, 0x20, 0]);
        let zero = Filler::Zero.span(Encoding::Ascii, 5, 3).unwrap();
        assert_eq!(bytes(zero), [0; 3]);
    }
}
