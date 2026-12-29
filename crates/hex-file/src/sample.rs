//! The bytes for the map of a file.

use std::io;

use hex_core::{Histogram, Map};

use crate::{Progress, Snapshot};

/// How many parts the map has.
pub const MAP_PARTS: u64 = 512;
/// The most that is read of each part: a big file is seen by samples, so it opens at once.
const MAX_PART: u64 = 64 << 10;

/// Reads the map, or `None` when it is stopped.
pub fn sample(snapshot: &Snapshot, progress: &Progress) -> io::Result<Option<Map>> {
    let count = MAP_PARTS.min(snapshot.len());
    let at = |part: u64| {
        // In 128 bits: the size of a disk by the parts does not fit in 64.
        let offset = u128::from(snapshot.len()) * u128::from(part) / u128::from(count.max(1));
        offset as u64
    };
    let mut parts = Vec::with_capacity(count as usize);
    for part in 0..count {
        if progress.is_stopped() {
            return Ok(None);
        }
        let (start, end) = (at(part), at(part + 1));
        let mut histogram = Histogram::default();
        histogram.add(&snapshot.read(start, (end - start).min(MAX_PART) as usize)?);
        parts.push(histogram);
    }
    Ok(Some(Map::new(parts)))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use hex_core::{Class, Encoding};
    use pretty_assertions::assert_eq;

    use super::*;
    use crate::Source;

    fn bands(content: &[u8]) -> Vec<(Class, usize)> {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("file");
        std::fs::write(&path, content).unwrap();
        let source = Snapshot::from(Source::open(&path).unwrap());
        let map = sample(&source, &Progress::default()).unwrap().unwrap();
        map.bands(Encoding::Ascii)
    }

    #[test]
    fn the_whole_file_from_start_to_end() {
        let half = [vec![0; 5000], vec![b'a'; 5000]].concat();
        assert_eq!(bands(&half), [(Class::Filler, 256), (Class::Text, 256)]);
        assert_eq!(bands(b"abc"), [(Class::Text, 3)], "fewer bytes than parts");
        assert_eq!(bands(b""), []);
    }
}
