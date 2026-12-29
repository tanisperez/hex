//! Which part of a file is in memory: a piece around what is on screen. The next one is read before
//! the view gets to its end.

use std::ops::Range;
use std::sync::Arc;

use hex_core::{Change, Spans};

/// How much is read before and after what is on screen.
const AROUND: u64 = 512 << 10;
/// How near the end of the piece asks for another.
const MARGIN: u64 = 128 << 10;
/// The most new bytes that a piece takes from a change. The rest are read as any other.
const MAX_ADDED: u64 = 1 << 20;

/// A piece of a file.
#[derive(Debug, Clone)]
pub struct Piece {
    pub offset: u64,
    pub bytes: Arc<[u8]>,
}

impl Default for Piece {
    fn default() -> Self {
        Piece {
            offset: 0,
            bytes: Arc::from([]),
        }
    }
}

impl Piece {
    pub fn range(&self) -> Range<u64> {
        self.offset..self.offset + self.bytes.len() as u64
    }

    /// The place of a byte of the file in [`Self::bytes`].
    pub fn index(&self, offset: u64) -> Option<usize> {
        let index = usize::try_from(offset.checked_sub(self.offset)?).ok()?;
        (index < self.bytes.len()).then_some(index)
    }

    /// Some bytes of the file, when all of them are here.
    pub fn slice(&self, range: Range<u64>) -> Option<&[u8]> {
        let here = self.range();
        if range.start < here.start || range.end > here.end {
            return None;
        }
        let start = (range.start - here.start) as usize;
        self.bytes
            .get(start..start + (range.end - range.start) as usize)
    }

    /// The piece after a change, so the screen shows it at once. `spans` are the bytes of the file
    /// once it is made, and `known` the new ones, when they are not only in the disk.
    pub fn changed(&self, change: &Change, spans: &Spans, known: Option<&[u8]>) -> Piece {
        let here = self.range();
        let (at, gone) = (change.at, change.at + change.removed);
        let added = change.added_len();
        if at >= here.end {
            return self.clone();
        }
        if gone <= here.start && at < here.start {
            // All of it moves.
            return Piece {
                offset: here.start - change.removed + added,
                bytes: self.bytes.clone(),
            };
        }
        let before = &self.bytes[..at.saturating_sub(here.start) as usize];
        let offset = here.start.min(at);
        // Without the bytes before the change, the piece starts at it.
        let offset = if before.is_empty() { at } else { offset };
        let taken = added.min(MAX_ADDED);
        let new = match known {
            Some(known) if known.len() as u64 == added => Some(known.to_vec()),
            _ => spans.in_memory(at..at + taken),
        };
        let mut bytes = before.to_vec();
        if let Some(new) = new {
            let whole = new.len() as u64 == added;
            bytes.extend(new);
            if whole && gone < here.end {
                bytes.extend(&self.bytes[gone.saturating_sub(here.start) as usize..]);
            }
        }
        Piece {
            offset,
            bytes: bytes.into(),
        }
    }
}

/// What to read so `needed` is in memory, with some room around. `None` when `loaded` is enough.
pub fn wanted(loaded: Range<u64>, needed: Range<u64>, len: u64) -> Option<Range<u64>> {
    if needed.is_empty() {
        return None;
    }
    let before = loaded.start == 0 || needed.start >= loaded.start + MARGIN;
    let after = loaded.end >= len || needed.end + MARGIN <= loaded.end;
    if needed.start >= loaded.start && needed.end <= loaded.end && before && after {
        return None;
    }
    Some(needed.start.saturating_sub(AROUND)..needed.end.saturating_add(AROUND).min(len))
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    const LEN: u64 = 100 << 20;

    #[test]
    fn a_small_file_is_read_once() {
        assert_eq!(wanted(0..0, 0..500, 3000), Some(0..3000));
        assert_eq!(wanted(0..3000, 2500..3000, 3000), None);
        assert_eq!(wanted(0..0, 0..0, 0), None);
    }

    #[test]
    fn the_next_piece_comes_before_the_end() {
        let first = wanted(0..0, 0..1000, LEN).unwrap_or_default();
        assert_eq!(first, 0..1000 + AROUND);
        assert_eq!(wanted(first.clone(), 5000..6000, LEN), None);
        let near = first.end - 2000..first.end - 1000;
        let next = wanted(first, near.clone(), LEN).unwrap_or_default();
        assert_eq!(next, near.start.saturating_sub(AROUND)..near.end + AROUND);
        // What was just read is enough for what asked for it.
        assert_eq!(wanted(next, near, LEN), None);
    }

    #[test]
    fn a_piece_gives_its_bytes() {
        let piece = Piece {
            offset: 100,
            bytes: Arc::from([1, 2, 3, 4]),
        };
        assert_eq!(piece.slice(101..103), Some(&[2, 3][..]));
        assert_eq!(piece.slice(99..101), None);
        assert_eq!(piece.slice(103..105), None);
        assert_eq!(piece.index(103), Some(3));
        assert_eq!(piece.index(104), None);
        assert_eq!(piece.index(3), None);
    }

    #[test]
    fn a_change_shows_at_once() {
        use hex_core::{Edits, Span};
        let piece = Piece {
            offset: 100,
            bytes: Arc::from([0, 1, 2, 3, 4, 5]),
        };
        let after = |at, removed, added: &[u8]| {
            let change = Change::new(at, removed, Span::new(added));
            let mut edits = Edits::new(1000);
            edits.apply(std::slice::from_ref(&change), |_| None);
            let piece = piece.changed(&change, edits.spans(), None);
            (piece.offset, piece.bytes.to_vec())
        };
        assert_eq!(after(102, 2, &[8, 9]), (100, vec![0, 1, 8, 9, 4, 5]));
        assert_eq!(after(102, 0, &[8, 9]), (100, vec![0, 1, 8, 9, 2, 3, 4, 5]));
        assert_eq!(after(102, 3, &[]), (100, vec![0, 1, 5]));
        assert_eq!(after(104, 50, &[8]), (100, vec![0, 1, 2, 3, 8]));
        assert_eq!(after(100, 1, &[8]), (100, vec![8, 1, 2, 3, 4, 5]));
        // Out of the piece, before and after it.
        assert_eq!(after(10, 2, &[]), (98, vec![0, 1, 2, 3, 4, 5]));
        assert_eq!(after(10, 0, &[7; 4]), (104, vec![0, 1, 2, 3, 4, 5]));
        assert_eq!(after(106, 1, &[8]), (100, vec![0, 1, 2, 3, 4, 5]));
        // Around its start.
        assert_eq!(after(99, 2, &[8]), (99, vec![8, 1, 2, 3, 4, 5]));
        assert_eq!(after(90, 100, &[8]), (90, vec![8]));
    }

    #[test]
    fn what_comes_back_from_the_disk() {
        use hex_core::{Edits, Span};
        let piece = Piece {
            offset: 0,
            bytes: Arc::from([0, 1, 9, 3]),
        };
        let mut edits = Edits::new(4);
        edits.apply(&[Change::new(2, 1, Span::new(&[9]))], |_| None);
        let step = edits.undo(|_| None).map(|step| step.changes);
        let step = step.unwrap_or_default();
        let known = piece.changed(&step[0], edits.spans(), Some(&[2]));
        assert_eq!(*known.bytes, [0, 1, 2, 3]);
        // Only what is sure stays, and the rest is read.
        let unknown = piece.changed(&step[0], edits.spans(), None);
        assert_eq!(*unknown.bytes, [0, 1]);
    }
}
