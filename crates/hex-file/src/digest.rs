//! What the information of a file needs to read all of it: the checksums and how often each byte
//! appears.

use std::io;

use hex_core::Histogram;
use md5::{Digest as _, Md5};
use sha1::Sha1;
use sha2::Sha256;

use crate::{CHUNK, Progress, Snapshot};

/// The checksums of a file, in hexadecimal, and its bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Report {
    pub crc32: String,
    pub md5: String,
    pub sha1: String,
    pub sha256: String,
    pub histogram: Histogram,
}

/// Reads the whole file, or `None` when it is stopped.
pub fn report(snapshot: &Snapshot, progress: &Progress) -> io::Result<Option<Report>> {
    let mut crc32 = crc32fast::Hasher::new();
    let (mut md5, mut sha1, mut sha256) = (Md5::new(), Sha1::new(), Sha256::new());
    let mut histogram = Histogram::default();
    let mut offset = 0;
    while offset < snapshot.len() {
        if progress.is_stopped() {
            return Ok(None);
        }
        let chunk = snapshot.read(offset, CHUNK)?;
        crc32.update(&chunk);
        md5.update(&chunk);
        sha1.update(&chunk);
        sha256.update(&chunk);
        histogram.add(&chunk);
        offset += chunk.len() as u64;
        progress.set(offset);
    }
    Ok(Some(Report {
        crc32: format!("{:08X}", crc32.finalize()),
        md5: hex(&md5.finalize()),
        sha1: hex(&sha1.finalize()),
        sha256: hex(&sha256.finalize()),
        histogram,
    }))
}

fn hex(bytes: &[u8]) -> String {
    let mut text = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        hex_core::copy::push_hex(&mut text, *byte, false);
    }
    text
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;
    use crate::Source;

    #[test]
    fn known_checksums() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("file");
        std::fs::write(&path, b"abc").unwrap();
        let source = Snapshot::from(Source::open(&path).unwrap());
        let progress = Progress::default();
        let read = report(&source, &progress).unwrap().unwrap();
        assert_eq!(read.crc32, "352441C2");
        assert_eq!(read.md5, "900150983cd24fb0d6963f7d28e17f72");
        assert_eq!(read.sha1, "a9993e364706816aba3e25717850c26c9cd0d89d");
        assert_eq!(
            read.sha256,
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(read.histogram.total(), 3);
        assert_eq!(progress.done(), 3);
        progress.stop();
        assert_eq!(report(&source, &progress).unwrap(), None);
    }
}
