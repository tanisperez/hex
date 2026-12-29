//! An open file with its changes: what every view, search and copy reads.

use std::io;
use std::ops::Range;
use std::path::Path;
use std::sync::Arc;

use hex_core::{Edits, Spans};

use crate::{SavePlan, Saved, Source};

/// The bytes that a save wrote over, each with its offset.
pub(crate) type Kept = Vec<(u64, Vec<u8>)>;

/// The file as it was on the disk at some moment.
#[derive(Debug, Clone)]
struct Version {
    source: Arc<Source>,
    /// What the save of the next version wrote over, when it did not write another file. This
    /// version is then the next one with these bytes in their places.
    kept: Option<Arc<Kept>>,
}

/// The bytes of the file with its changes, as they were at some moment. Cheap to clone and to send
/// to another thread.
#[derive(Debug, Clone)]
pub struct Snapshot {
    versions: Arc<Vec<Version>>,
    spans: Spans,
}

impl Snapshot {
    pub fn len(&self) -> u64 {
        self.spans.len()
    }

    pub fn is_empty(&self) -> bool {
        self.spans.is_empty()
    }

    /// The file on the disk.
    pub fn source(&self) -> &Arc<Source> {
        // There is always one: the file as it was opened.
        &self.versions[self.versions.len() - 1].source
    }

    pub fn path(&self) -> &Path {
        self.source().path()
    }

    /// Reads `len` bytes from `offset`, or up to the end. A file on the disk that is shorter than
    /// when it was opened is an error: what is missing is not invented.
    pub fn read(&self, offset: u64, len: usize) -> io::Result<Vec<u8>> {
        let len = (self.len().saturating_sub(offset)).min(len as u64) as usize;
        let mut buffer = vec![0; len];
        self.read_into(offset, &mut buffer)?;
        Ok(buffer)
    }

    pub(crate) fn read_into(&self, offset: u64, buffer: &mut [u8]) -> io::Result<()> {
        let mut done = 0;
        for (span, part) in self.spans.within(offset..offset + buffer.len() as u64) {
            let count = (part.end - part.start) as usize;
            let out = &mut buffer[done..done + count];
            if let Some((version, from)) = span.write(part.start, out) {
                self.read_version(version as usize, from, out)?;
            }
            done += count;
        }
        match done == buffer.len() {
            true => Ok(()),
            false => Err(io::ErrorKind::UnexpectedEof.into()),
        }
    }

    fn read_version(&self, index: usize, offset: u64, buffer: &mut [u8]) -> io::Result<()> {
        // A version whose file was written over is read from the ones after it.
        let last = (index..self.versions.len())
            .find(|index| self.versions[*index].kept.is_none())
            .ok_or(io::ErrorKind::NotFound)?;
        self.versions[last].source.read_into(offset, buffer)?;
        let end = offset + buffer.len() as u64;
        for version in self.versions[index..last].iter().rev() {
            for (start, bytes) in version.kept.iter().flat_map(|kept| kept.iter()) {
                let (from, to) = (offset.max(*start), end.min(start + bytes.len() as u64));
                if from < to {
                    buffer[(from - offset) as usize..(to - offset) as usize]
                        .copy_from_slice(&bytes[(from - start) as usize..(to - start) as usize]);
                }
            }
        }
        Ok(())
    }

    /// Some bytes of the file on the disk, without the changes.
    pub(crate) fn read_stored(&self, range: Range<u64>) -> io::Result<Vec<u8>> {
        let mut bytes = vec![0; (range.end - range.start) as usize];
        self.source().read_into(range.start, &mut bytes)?;
        Ok(bytes)
    }
}

impl From<Source> for Snapshot {
    fn from(source: Source) -> Self {
        Buffer::new(source).snapshot()
    }
}

/// An open file and its changes, saved or not.
#[derive(Debug)]
pub struct Buffer {
    versions: Arc<Vec<Version>>,
    pub edits: Edits,
}

impl Buffer {
    pub fn new(source: Source) -> Self {
        Buffer {
            edits: Edits::new(source.len()),
            versions: Arc::new(vec![Version {
                source: Arc::new(source),
                kept: None,
            }]),
        }
    }

    pub fn len(&self) -> u64 {
        self.edits.len()
    }

    pub fn is_empty(&self) -> bool {
        self.edits.is_empty()
    }

    /// The file on the disk.
    pub fn source(&self) -> &Arc<Source> {
        &self.versions[self.versions.len() - 1].source
    }

    /// The bytes of now.
    pub fn snapshot(&self) -> Snapshot {
        Snapshot {
            versions: self.versions.clone(),
            spans: self.edits.spans().clone(),
        }
    }

    /// What there is to save, to do it in the background.
    pub fn plan(&self) -> SavePlan {
        SavePlan::new(self.snapshot(), &self.edits, self.versions.len() == 1)
    }

    /// The bytes of now are the ones of the disk, once a plan of now is saved. The steps to undo
    /// stay.
    pub fn saved(&mut self, saved: Saved) {
        let versions = Arc::make_mut(&mut self.versions);
        if let Some(last) = versions.last_mut() {
            last.kept = saved.kept.map(Arc::new);
        }
        versions.push(Version {
            source: Arc::new(saved.source),
            kept: None,
        });
        self.edits.saved();
    }
}
