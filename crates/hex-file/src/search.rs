//! Looking for some bytes in a whole file.

use std::io;

use memchr::memmem::Finder;

use crate::{CHUNK, Progress, Source};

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

/// Looks for `needle`, which is not empty. Stopped, it returns what it had found.
pub fn search(source: &Source, needle: &[u8], progress: &Progress) -> io::Result<Found> {
    let mut found = Found::default();
    if needle.is_empty() || needle.len() as u64 > source.len() {
        return Ok(found);
    }
    let finder = Finder::new(needle);
    let mut start = 0;
    while start + needle.len() as u64 <= source.len() && !progress.is_stopped() {
        // A result that starts in this chunk may end in the next one.
        let chunk = source.read(start, CHUNK + needle.len() - 1)?;
        let mut from = 0;
        while let Some(place) = finder.find(&chunk[from..]) {
            let offset = start + (from + place) as u64;
            if found.hits.len() == MAX_HITS {
                found.more = true;
                return Ok(found);
            }
            let before = offset.min(CONTEXT_BEFORE as u64) as usize;
            found.hits.push(Hit {
                offset,
                context: source.read(offset - before as u64, before + CONTEXT_AFTER)?,
                before,
            });
            from += place + needle.len();
        }
        start += CHUNK.max(from) as u64;
        progress.set(start.min(source.len()));
    }
    Ok(found)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    fn find(content: &[u8], needle: &[u8]) -> Found {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("file");
        std::fs::write(&path, content).unwrap();
        let source = Source::open(&path).unwrap();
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
        let found = search(&Source::open(&path).unwrap(), b"ab", &progress).unwrap();
        assert_eq!(found, Found::default());
    }
}
