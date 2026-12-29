//! The changes of a file that are not saved yet. The file is a list of spans: parts of it as they are
//! on the disk, and bytes that are new. So a change costs the same in a file of any size, and
//! nothing is copied until it is saved.

use std::ops::Range;
use std::sync::Arc;

/// Up to this many bytes, two new spans that touch become one: typing leaves one span, not one for
/// each byte.
const JOINED: u64 = 4096;

/// The bytes that a span adds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Added {
    /// Some bytes, over and over when the span is longer. Never empty.
    Bytes(Arc<[u8]>),
    /// Bytes without a pattern. The same seed gives the same ones.
    Random(u64),
}

impl Added {
    fn write(&self, from: u64, out: &mut [u8]) {
        match self {
            Added::Bytes(bytes) => {
                let mut at = (from % bytes.len() as u64) as usize;
                let mut rest = out;
                while !rest.is_empty() {
                    let count = rest.len().min(bytes.len() - at);
                    let (now, after) = rest.split_at_mut(count);
                    now.copy_from_slice(&bytes[at..at + count]);
                    rest = after;
                    at = 0;
                }
            }
            Added::Random(seed) => {
                for (offset, byte) in (from..).zip(out) {
                    *byte = random(*seed, offset);
                }
            }
        }
    }
}

/// SplitMix64: any byte can be known without the ones before it.
fn random(seed: u64, offset: u64) -> u8 {
    let mut word = seed.wrapping_add((offset / 8 + 1).wrapping_mul(0x9e37_79b9_7f4a_7c15));
    word = (word ^ (word >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    word = (word ^ (word >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    word ^= word >> 31;
    word.to_le_bytes()[(offset % 8) as usize]
}

/// Some bytes one after another.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Span {
    /// `len` bytes from `from` of one of the versions of the file on the disk.
    Stored {
        version: u32,
        from: u64,
        len: u64,
    },
    Added {
        bytes: Added,
        from: u64,
        len: u64,
    },
}

impl Span {
    /// Some new bytes. `None` when there are none.
    pub fn new(bytes: &[u8]) -> Option<Self> {
        Self::repeated(bytes, 0, bytes.len() as u64)
    }

    /// `len` bytes that repeat `bytes`, from the one at `from`.
    pub fn repeated(bytes: &[u8], from: u64, len: u64) -> Option<Self> {
        (len > 0 && !bytes.is_empty()).then(|| Span::Added {
            bytes: Added::Bytes(bytes.into()),
            from: from % bytes.len() as u64,
            len,
        })
    }

    pub fn random(seed: u64, len: u64) -> Option<Self> {
        (len > 0).then_some(Span::Added {
            bytes: Added::Random(seed),
            from: 0,
            len,
        })
    }

    pub fn len(&self) -> u64 {
        match self {
            Span::Stored { len, .. } | Span::Added { len, .. } => *len,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// A part of it.
    fn part(&self, range: Range<u64>) -> Self {
        let mut part = self.clone();
        match &mut part {
            Span::Stored { from, len, .. } | Span::Added { from, len, .. } => {
                *from += range.start;
                *len = range.end - range.start;
            }
        }
        part
    }

    /// Writes the bytes from `at`, or returns where they are on the disk.
    pub fn write(&self, at: u64, out: &mut [u8]) -> Option<(u32, u64)> {
        match self {
            Span::Stored { version, from, .. } => Some((*version, from + at)),
            Span::Added { bytes, from, .. } => {
                bytes.write(from + at, out);
                None
            }
        }
    }

    /// Makes it longer with the one that follows it, when both are the same thing.
    fn join(&mut self, next: &Span) -> bool {
        match (self, next) {
            (
                Span::Stored { version, from, len },
                Span::Stored {
                    version: other,
                    from: start,
                    len: more,
                },
            ) if version == other && *from + *len == *start => {
                *len += more;
                true
            }
            (
                Span::Added { bytes, from, len },
                Span::Added {
                    bytes: other,
                    from: start,
                    len: more,
                },
            ) => {
                if bytes == other && *from + *len == *start {
                    *len += more;
                    return true;
                }
                if *len + *more > JOINED {
                    return false;
                }
                let mut joined = vec![0; (*len + *more) as usize];
                let (first, second) = joined.split_at_mut(*len as usize);
                bytes.write(*from, first);
                other.write(*start, second);
                *len += more;
                *from = 0;
                *bytes = Added::Bytes(joined.into());
                true
            }
            _ => false,
        }
    }
}

/// The spans of a file, in order. Cheap to clone, so a thread can read them while they change.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Spans {
    /// Each one with its first offset.
    spans: Arc<Vec<(u64, Span)>>,
    len: u64,
}

impl Spans {
    /// A version of the file, whole.
    pub fn stored(version: u32, len: u64) -> Self {
        let span = Span::Stored {
            version,
            from: 0,
            len,
        };
        Builder::default().with(span).build()
    }

    pub fn len(&self) -> u64 {
        self.len
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// Every span with its first offset.
    pub fn iter(&self) -> impl Iterator<Item = &(u64, Span)> {
        self.spans.iter()
    }

    /// The spans that have some byte of `range`, and which part of each one.
    pub fn within(&self, range: Range<u64>) -> impl Iterator<Item = (&Span, Range<u64>)> {
        let first = self
            .spans
            .partition_point(|(start, span)| start + span.len() <= range.start);
        self.spans[first..]
            .iter()
            .take_while(move |(start, _)| *start < range.end)
            .map(move |(start, span)| {
                let from = range.start.max(*start) - start;
                let to = range.end.min(start + span.len()) - start;
                (span, from..to)
            })
    }

    /// The bytes of `range`, when none of them is on the disk.
    pub fn in_memory(&self, range: Range<u64>) -> Option<Vec<u8>> {
        let mut bytes = vec![0; (range.end.min(self.len).saturating_sub(range.start)) as usize];
        let mut done = 0;
        for (span, part) in self.within(range) {
            let count = (part.end - part.start) as usize;
            if span
                .write(part.start, &mut bytes[done..done + count])
                .is_some()
            {
                return None;
            }
            done += count;
        }
        Some(bytes)
    }
}

/// Puts spans one after another.
#[derive(Default)]
struct Builder {
    spans: Vec<(u64, Span)>,
    len: u64,
}

impl Builder {
    fn push(&mut self, span: Span) {
        if span.is_empty() {
            return;
        }
        let more = span.len();
        let joined = self
            .spans
            .last_mut()
            .is_some_and(|(_, last)| last.join(&span));
        if !joined {
            self.spans.push((self.len, span));
        }
        self.len += more;
    }

    fn with(mut self, span: Span) -> Self {
        self.push(span);
        self
    }

    fn build(self) -> Spans {
        Spans {
            spans: Arc::new(self.spans),
            len: self.len,
        }
    }
}

/// Some bytes in the place of others.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Change {
    pub at: u64,
    /// How many bytes go away.
    pub removed: u64,
    pub added: Vec<Span>,
}

impl Change {
    pub fn new(at: u64, removed: u64, added: impl IntoIterator<Item = Span>) -> Self {
        Change {
            at,
            removed,
            added: added.into_iter().collect(),
        }
    }

    pub fn added_len(&self) -> u64 {
        self.added.iter().map(Span::len).sum()
    }
}

impl Spans {
    /// Makes some changes at once, and returns the ones that undo them. They are in order, they do
    /// not overlap, and their offsets are the ones of now.
    fn apply(&mut self, changes: &[Change]) -> Vec<Change> {
        let mut built = Builder::default();
        let mut undo = Vec::with_capacity(changes.len());
        let mut done = 0;
        let mut spans = self.spans.iter().peekable();
        // Goes on to `end`, and gives every part on the way.
        let mut advance = |done: &mut u64, end: u64, give: &mut dyn FnMut(Span)| {
            while *done < end {
                let Some((start, span)) = spans.peek() else {
                    return;
                };
                let to = end.min(start + span.len());
                give(span.part(*done - start..to - start));
                *done = to;
                if to == start + span.len() {
                    spans.next();
                }
            }
        };
        for change in changes {
            advance(&mut done, change.at, &mut |span| built.push(span));
            let at = built.len;
            let mut removed = Vec::new();
            advance(&mut done, change.at + change.removed, &mut |span| {
                removed.push(span)
            });
            for span in &change.added {
                built.push(span.clone());
            }
            undo.push(Change {
                at,
                removed: built.len - at,
                added: removed,
            });
        }
        advance(&mut done, self.len, &mut |span| built.push(span));
        *self = built.build();
        undo
    }
}

/// What is different from the file on the disk.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Counts {
    /// The bytes that are others.
    pub changed: u64,
    /// The bytes that the file has more, and the ones it has less.
    pub inserted: u64,
    pub removed: u64,
}

impl Counts {
    pub fn total(&self) -> u64 {
        self.changed + self.inserted + self.removed
    }
}

/// The most bytes of a step that are remembered.
const MAX_KNOWN: u64 = 64 << 10;

/// Something that was done or undone at once.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Step {
    pub changes: Vec<Change>,
    /// The bytes that come with its only change, when someone had them: a step back puts bytes of
    /// the disk on the screen, and this way nobody waits for it.
    pub known: Option<Vec<u8>>,
}

/// A file with its changes, and the way back.
#[derive(Debug, Clone)]
pub struct Edits {
    spans: Spans,
    /// The version that is on the disk, and its size.
    version: u32,
    stored: u64,
    /// What undoes each step, the last one at the end, and what makes again the ones undone.
    undo: Vec<Step>,
    redo: Vec<Step>,
    /// How many steps the file on the disk has. `None` when there is no way back to it.
    saved: Option<usize>,
    counts: Counts,
}

impl Edits {
    /// A file of `len` bytes, version 0.
    pub fn new(len: u64) -> Self {
        Edits {
            spans: Spans::stored(0, len),
            version: 0,
            stored: len,
            undo: Vec::new(),
            redo: Vec::new(),
            saved: Some(0),
            counts: Counts::default(),
        }
    }

    pub fn spans(&self) -> &Spans {
        &self.spans
    }

    pub fn len(&self) -> u64 {
        self.spans.len
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn counts(&self) -> Counts {
        self.counts
    }

    /// Whether there is something to save.
    pub fn is_dirty(&self) -> bool {
        self.saved != Some(self.undo.len())
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    /// Changes the bytes and returns the step that undoes it.
    fn make(
        &mut self,
        changes: &[Change],
        known: impl FnOnce(Range<u64>) -> Option<Vec<u8>>,
    ) -> Step {
        let known = match changes {
            [only] if only.removed <= MAX_KNOWN => known(only.at..only.at + only.removed),
            _ => None,
        };
        let changes = self.spans.apply(changes);
        Step { changes, known }
    }

    /// Makes some changes as one step: in order, not overlapping, with the offsets of now. `known`
    /// gives the bytes that go away, when they are at hand.
    pub fn apply(&mut self, changes: &[Change], known: impl FnOnce(Range<u64>) -> Option<Vec<u8>>) {
        if self.saved.is_some_and(|saved| saved > self.undo.len()) {
            self.saved = None;
        }
        self.redo.clear();
        let undo = self.make(changes, known);
        self.undo.push(undo);
        self.count();
    }

    /// Changes again the bytes of the last step, as part of it: the second digit of a byte.
    pub fn amend(&mut self, change: &Change) {
        let same = self.saved != Some(self.undo.len())
            && self.redo.is_empty()
            && change.removed == change.added_len()
            && self.undo.last().is_some_and(|last| {
                matches!(last.changes.as_slice(), [last] if last.at == change.at && last.removed == change.removed)
            });
        if !same {
            return self.apply(std::slice::from_ref(change), |_| None);
        }
        self.spans.apply(std::slice::from_ref(change));
        self.count();
    }

    /// Goes one step back, and returns what it changed.
    pub fn undo(&mut self, known: impl FnOnce(Range<u64>) -> Option<Vec<u8>>) -> Option<Step> {
        let step = self.undo.pop()?;
        let redo = self.make(&step.changes, known);
        self.redo.push(redo);
        self.count();
        Some(step)
    }

    pub fn redo(&mut self, known: impl FnOnce(Range<u64>) -> Option<Vec<u8>>) -> Option<Step> {
        let step = self.redo.pop()?;
        let undo = self.make(&step.changes, known);
        self.undo.push(undo);
        self.count();
        Some(step)
    }

    /// The bytes of now are on the disk, as another version of the file. The steps stay.
    pub fn saved(&mut self) {
        self.version += 1;
        self.stored = self.len();
        self.spans = Spans::stored(self.version, self.stored);
        self.saved = Some(self.undo.len());
        self.count();
    }

    fn is_new(&self, span: &Span) -> bool {
        !matches!(span, Span::Stored { version, .. } if *version == self.version)
    }

    fn count(&mut self) {
        let added: u64 = self
            .spans
            .iter()
            .filter(|(_, span)| self.is_new(span))
            .map(|(_, span)| span.len())
            .sum();
        let kept = self.len() - added;
        let gone = self.stored.saturating_sub(kept);
        let changed = added.min(gone);
        self.counts = Counts {
            changed,
            inserted: added - changed,
            removed: gone - changed,
        };
    }

    /// The parts of `range` that are not on the disk, in order.
    pub fn changed(&self, range: Range<u64>) -> Vec<Range<u64>> {
        let mut changed: Vec<Range<u64>> = Vec::new();
        let mut at = range.start;
        for (span, part) in self.spans.within(range) {
            let end = at + (part.end - part.start);
            if self.is_new(span) {
                match changed.last_mut() {
                    Some(last) if last.end == at => last.end = end,
                    _ => changed.push(at..end),
                }
            }
            at = end;
        }
        changed
    }

    /// Whether some byte of `range` is not on the disk.
    pub fn has_changed(&self, range: Range<u64>) -> bool {
        self.spans.within(range).any(|(span, _)| self.is_new(span))
    }

    /// The bytes to write over the file when it keeps its size and the rest of it does not move.
    /// `None` when the whole file has to be written, or when they are more than `most`.
    pub fn in_place(&self, most: u64) -> Option<Vec<Range<u64>>> {
        let stays = self.spans.iter().all(|(start, span)| match span {
            Span::Stored { version, from, .. } if *version == self.version => from == start,
            _ => true,
        });
        let fits = self.len() == self.stored && self.counts.changed <= most;
        (stays && fits).then(|| self.changed(0..self.len()))
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::single_range_in_vec_init)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    /// The bytes of a file whose version 0 is `disk`.
    fn read(spans: &Spans, disk: &[u8]) -> String {
        let mut text = Vec::new();
        for (_, span) in spans.iter() {
            let mut bytes = vec![0; span.len() as usize];
            if let Some((version, from)) = span.write(0, &mut bytes) {
                assert_eq!(version, 0);
                let from = from as usize;
                bytes.copy_from_slice(&disk[from..from + span.len() as usize]);
            }
            text.extend(bytes);
        }
        String::from_utf8(text).unwrap()
    }

    fn change(at: u64, removed: u64, added: &str) -> Change {
        Change::new(at, removed, Span::new(added.as_bytes()))
    }

    const DISK: &[u8] = b"0123456789";

    #[test]
    fn writes_over_inserts_and_deletes() {
        let mut edits = Edits::new(10);
        edits.apply(&[change(2, 2, "ab")], |_| None);
        assert_eq!(read(edits.spans(), DISK), "01ab456789");
        edits.apply(&[change(0, 0, "XY")], |_| None);
        assert_eq!(read(edits.spans(), DISK), "XY01ab456789");
        edits.apply(&[change(3, 2, "")], |_| None);
        assert_eq!(read(edits.spans(), DISK), "XY0b456789");
        edits.apply(&[change(10, 0, "end")], |_| None);
        assert_eq!(read(edits.spans(), DISK), "XY0b456789end");
        for expected in ["XY0b456789", "XY01ab456789", "01ab456789", "0123456789"] {
            edits.undo(|_| None).unwrap();
            assert_eq!(read(edits.spans(), DISK), expected);
        }
        assert_eq!(edits.undo(|_| None), None);
        assert_eq!(edits.spans(), &Spans::stored(0, 10), "in one span again");
        while edits.redo(|_| None).is_some() {}
        assert_eq!(read(edits.spans(), DISK), "XY0b456789end");
    }

    #[test]
    fn several_changes_are_one_step() {
        let mut edits = Edits::new(10);
        edits.apply(
            &[change(0, 1, "aaa"), change(4, 2, ""), change(9, 1, "z")],
            |_| None,
        );
        assert_eq!(read(edits.spans(), DISK), "aaa123678z");
        edits.undo(|_| None).unwrap();
        assert_eq!(read(edits.spans(), DISK), "0123456789");
        edits.redo(|_| None).unwrap();
        assert_eq!(read(edits.spans(), DISK), "aaa123678z");
    }

    #[test]
    fn a_random_walk_goes_back_and_forward() {
        // The same as a plain vector would do, whatever the order of the changes.
        let mut edits = Edits::new(10);
        let mut plain = DISK.to_vec();
        let mut states = vec![plain.clone()];
        for turn in 0..400u64 {
            let pick = |salt: u64, most: usize| {
                let word = (0..4).fold(0, |word, byte| {
                    word << 8 | usize::from(random(turn * 7 + salt, byte))
                });
                word % (most + 1)
            };
            let at = pick(1, plain.len());
            let removed = pick(2, (plain.len() - at).min(5));
            let added: String = "abcdefg"[..pick(3, 7)].into();
            edits.apply(&[change(at as u64, removed as u64, &added)], |_| None);
            plain.splice(at..at + removed, added.bytes());
            assert_eq!(read(edits.spans(), DISK).as_bytes(), plain);
            states.push(plain.clone());
        }
        for state in states.iter().rev().skip(1) {
            edits.undo(|_| None).unwrap();
            assert_eq!(read(edits.spans(), DISK).as_bytes(), state);
        }
        for state in states.iter().skip(1) {
            edits.redo(|_| None).unwrap();
            assert_eq!(read(edits.spans(), DISK).as_bytes(), state);
        }
    }

    #[test]
    fn the_two_digits_of_a_byte_are_one_step() {
        let mut edits = Edits::new(10);
        edits.apply(&[change(3, 1, "a")], |_| None);
        edits.amend(&change(3, 1, "b"));
        assert_eq!(read(edits.spans(), DISK), "012b456789");
        edits.undo(|_| None).unwrap();
        assert_eq!(read(edits.spans(), DISK), "0123456789");
        edits.redo(|_| None).unwrap();
        assert_eq!(read(edits.spans(), DISK), "012b456789");
        // Saved between the two digits, the second one is something new to save.
        edits.saved();
        edits.amend(&change(3, 1, "c"));
        assert!(edits.is_dirty());
        edits.undo(|_| None).unwrap();
        assert!(!edits.is_dirty());
    }

    #[test]
    fn a_step_back_knows_its_bytes() {
        let mut edits = Edits::new(10);
        let digits =
            |range: Range<u64>| Some(DISK[range.start as usize..range.end as usize].into());
        edits.apply(&[change(3, 2, "ab")], digits);
        let step = edits.undo(|_| Some(b"ab".to_vec())).unwrap();
        assert_eq!(step.known.as_deref(), Some(&b"34"[..]));
        let step = edits.redo(digits).unwrap();
        assert_eq!(step.known.as_deref(), Some(&b"ab"[..]));
        assert_eq!(
            edits.undo(|_| None).unwrap().known.as_deref(),
            Some(&b"34"[..])
        );
        // Two changes at once have none.
        edits.apply(&[change(0, 1, "a"), change(5, 1, "b")], digits);
        assert_eq!(edits.undo(|_| None).unwrap().known, None);
    }

    #[test]
    fn typing_leaves_one_span() {
        let mut edits = Edits::new(10);
        for (at, letter) in ["a", "b", "c", "d"].iter().enumerate() {
            edits.apply(&[change(at as u64 + 3, 1, letter)], |_| None);
        }
        assert_eq!(edits.spans().iter().count(), 3);
        assert_eq!(edits.changed(0..10), [3..7]);
        assert_eq!(edits.changed(4..5), [4..5]);
        assert!(!edits.has_changed(7..10));
    }

    #[test]
    fn counts_what_is_different() {
        let counts = |changes: &[Change]| {
            let mut edits = Edits::new(10);
            edits.apply(changes, |_| None);
            let Counts {
                changed,
                inserted,
                removed,
            } = edits.counts();
            (changed, inserted, removed)
        };
        assert_eq!(counts(&[change(1, 4, "abcd")]), (4, 0, 0));
        assert_eq!(counts(&[change(1, 0, "abcdef")]), (0, 6, 0));
        assert_eq!(counts(&[change(1, 3, "")]), (0, 0, 3));
        assert_eq!(counts(&[change(1, 2, "abcde")]), (2, 3, 0));
        assert_eq!(counts(&[change(1, 5, "ab")]), (2, 0, 3));
    }

    #[test]
    fn saving_keeps_the_steps() {
        let mut edits = Edits::new(10);
        assert!(!edits.is_dirty());
        edits.apply(&[change(2, 2, "ab")], |_| None);
        assert!(edits.is_dirty());
        edits.saved();
        assert!(!edits.is_dirty());
        assert_eq!(edits.counts(), Counts::default());
        // Only what is undone is different from the file that was saved.
        edits.undo(|_| None).unwrap();
        assert!(edits.is_dirty());
        assert_eq!(edits.changed(0..10), [2..4]);
        edits.redo(|_| None).unwrap();
        assert!(!edits.is_dirty());
        // Another way from before the save: there is no way back to it.
        edits.undo(|_| None).unwrap();
        edits.apply(&[change(0, 1, "z")], |_| None);
        assert!(edits.is_dirty());
        edits.undo(|_| None).unwrap();
        assert!(edits.is_dirty());
    }

    #[test]
    fn what_can_be_written_over_the_file() {
        let mut edits = Edits::new(10);
        edits.apply(&[change(2, 2, "ab")], |_| None);
        edits.apply(&[change(8, 1, "c")], |_| None);
        assert_eq!(edits.in_place(100), Some(vec![2..4, 8..9]));
        assert_eq!(edits.in_place(2), None);
        // The same size, but the bytes in the middle have moved.
        let mut moved = Edits::new(10);
        moved.apply(&[change(0, 1, ""), change(5, 0, "a")], |_| None);
        assert_eq!(moved.len(), 10);
        assert_eq!(moved.in_place(100), None);
    }

    #[test]
    fn a_long_fill_takes_no_memory() {
        let mut edits = Edits::new(1 << 40);
        edits.apply(
            &[Change::new(
                10,
                1 << 39,
                Span::repeated(&[1, 2, 3], 1, 1 << 39),
            )],
            |_| None,
        );
        let spans = edits.spans();
        assert_eq!(spans.in_memory(10..15), Some(vec![2, 3, 1, 2, 3]));
        assert_eq!(spans.in_memory(13..16), Some(vec![2, 3, 1]));
        assert_eq!(spans.in_memory(9..12), None, "the first one is on the disk");
        let noise = Edits {
            spans: Builder::default()
                .with(Span::random(7, 100).unwrap())
                .build(),
            ..edits
        };
        let whole = noise.spans().in_memory(0..100).unwrap();
        let part = noise.spans().in_memory(37..60).unwrap();
        assert_eq!(whole[37..60], part);
        assert!(whole.iter().any(|byte| *byte != whole[0]));
    }
}
