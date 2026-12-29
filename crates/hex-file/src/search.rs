//! Looking for some bytes in a whole file.

use std::io;

use memchr::memmem::Finder;

use crate::{CHUNK, Progress, Snapshot};

/// The most results that are kept.
pub const MAX_HITS: usize = 10_000;
/// The bytes around a result that are kept to show it.
pub const CONTEXT_BEFORE: usize = 12;
pub const CONTEXT_AFTER: usize = 24;

/// One place with the bytes, and the ones around it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hit {
    pub offset: u64,
    /// Up to [`CONTEXT_BEFORE`] bytes before it, and [`CONTEXT_AFTER`] from it.
    pub context: Vec<u8>,
    /// How many bytes of `context` are before the result.
    pub before: usize,
}

/// Every place with the bytes, in order. They never overlap.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Found {
    pub hits: Vec<Hit>,
    /// Whether there may be more than [`MAX_HITS`].
    pub more: bool,
}

/// Every place with the bytes, only where, up to `most`: what a replacement changes. `None` when it
/// is stopped.
pub fn places(
    snapshot: &Snapshot,
    needle: &[u8],
    most: usize,
    progress: &Progress,
) -> io::Result<Option<(Vec<u64>, bool)>> {
    let mut places = Vec::new();
    let more = scan(snapshot, needle, progress, |offset| {
        let room = places.len() < most;
        if room {
            places.push(offset);
        }
        Ok(room)
    })?;
    Ok((!progress.is_stopped()).then_some((places, more)))
}

/// Looks for `needle`, which is not empty. Stopped, it returns what it had found.
pub fn search(snapshot: &Snapshot, needle: &[u8], progress: &Progress) -> io::Result<Found> {
    let mut found = Found::default();
    found.more = scan(snapshot, needle, progress, |offset| {
        if found.hits.len() == MAX_HITS {
            return Ok(false);
        }
        found.hits.push(hit(snapshot, offset)?);
        Ok(true)
    })?;
    Ok(found)
}

/// A result, with the bytes around it.
pub fn hit(snapshot: &Snapshot, offset: u64) -> io::Result<Hit> {
    let before = offset.min(CONTEXT_BEFORE as u64) as usize;
    Ok(Hit {
        offset,
        context: snapshot.read(offset - before as u64, before + CONTEXT_AFTER)?,
        before,
    })
}

/// Gives every place in order until `take` wants no more. Returns whether it stopped there.
fn scan(
    snapshot: &Snapshot,
    needle: &[u8],
    progress: &Progress,
    mut take: impl FnMut(u64) -> io::Result<bool>,
) -> io::Result<bool> {
    if needle.is_empty() || needle.len() as u64 > snapshot.len() {
        return Ok(false);
    }
    let finder = Finder::new(needle);
    let mut start = 0;
    while start + needle.len() as u64 <= snapshot.len() && !progress.is_stopped() {
        // A result that starts in this chunk may end in the next one.
        let chunk = snapshot.read(start, CHUNK + needle.len() - 1)?;
        let mut from = 0;
        while let Some(place) = finder.find(&chunk[from..]) {
            if !take(start + (from + place) as u64)? {
                return Ok(true);
            }
            from += place + needle.len();
        }
        start += CHUNK.max(from) as u64;
        progress.set(start.min(snapshot.len()));
    }
    Ok(false)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;
    use crate::Source;

    fn find(content: &[u8], needle: &[u8]) -> Found {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("file");
        std::fs::write(&path, content).unwrap();
        let source = Snapshot::from(Source::open(&path).unwrap());
        search(&source, needle, &Progress::default()).unwrap()
    }

    fn offsets(found: &Found) -> Vec<u64> {
        found.hits.iter().map(|hit| hit.offset).collect()
    }

    #[test]
    fn every_place_in_order() {
        let found = find(b"abcabcab", b"ab");
        assert_eq!(offsets(&found), [0, 3, 6]);
        assert!(!found.more);
        assert_eq!(found.hits[1].context, b"abcabcab");
        assert_eq!(found.hits[1].before, 3);
        assert_eq!(offsets(&find(b"aaaaa", b"aa")), [0, 2]);
        assert_eq!(offsets(&find(b"abc", b"abcd")), [0; 0]);
        assert_eq!(offsets(&find(b"", b"a")), [0; 0]);
        assert_eq!(offsets(&find(b"abc", b"")), [0; 0]);
    }

    #[test]
    fn a_result_between_two_chunks() {
        let mut content = vec![b'.'; CHUNK * 2 + 10];
        content[CHUNK - 2..CHUNK + 2].copy_from_slice(b"four");
        content[CHUNK * 2 + 6..].copy_from_slice(b"four");
        let expected = [CHUNK as u64 - 2, CHUNK as u64 * 2 + 6];
        assert_eq!(offsets(&find(&content, b"four")), expected);
        // The same places wherever the chunks end.
        let same = find(&vec![7; CHUNK + 5], &[7; 3]);
        assert_eq!(same.hits.len(), MAX_HITS);
        assert!(same.more);
    }

    #[test]
    fn a_stopped_search_ends() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("file");
        std::fs::write(&path, b"abab").unwrap();
        let progress = Progress::default();
        progress.stop();
        let found = search(
            &Snapshot::from(Source::open(&path).unwrap()),
            b"ab",
            &progress,
        )
        .unwrap();
        assert_eq!(found, Found::default());
    }

    #[test]
    fn only_the_places() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("file");
        std::fs::write(&path, b"abcabcab").unwrap();
        let snapshot = Snapshot::from(Source::open(&path).unwrap());
        let progress = Progress::default();
        let look = |most| places(&snapshot, b"ab", most, &progress).unwrap();
        assert_eq!(look(10), Some((vec![0, 3, 6], false)));
        assert_eq!(look(3), Some((vec![0, 3, 6], false)));
        assert_eq!(look(2), Some((vec![0, 3], true)));
        progress.stop();
        assert_eq!(look(10), None);
    }
}
