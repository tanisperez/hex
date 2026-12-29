//! Which part of a file is in memory: a piece around what is on screen. The next one is read before
//! the view gets to its end.

use std::ops::Range;
use std::sync::Arc;

/// How much is read before and after what is on screen.
const AROUND: u64 = 512 << 10;
/// How near the end of the piece asks for another.
const MARGIN: u64 = 128 << 10;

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
}
