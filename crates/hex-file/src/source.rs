//! A file open to read any part of it, whatever its size.

use std::fs::{self, File};
use std::io::{self, Read as _, Seek as _, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use thiserror::Error;

/// The most that is read of a file that does not say its size, such as the ones of `/proc`.
const MAX_UNSIZED: u64 = 64 << 20;

/// Why a file cannot be read.
#[derive(Debug, Error)]
pub enum FileError {
    #[error(transparent)]
    Io(#[from] io::Error),
    #[error("it is a folder")]
    Folder,
    /// A pipe, a socket or a device that has no end.
    #[error("it is not a file with a size")]
    NotSeekable,
}

/// What tells one version of a file from another.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Stamp {
    len: u64,
    modified: Option<SystemTime>,
}

impl Stamp {
    fn read(metadata: &fs::Metadata) -> Self {
        Stamp {
            len: metadata.len(),
            modified: metadata.modified().ok(),
        }
    }
}

#[derive(Debug)]
enum Bytes {
    File(File),
    /// A file that does not say its size.
    Memory(Vec<u8>),
}

/// An open file. It keeps reading the same one when another takes its name.
#[derive(Debug)]
pub struct Source {
    path: PathBuf,
    bytes: Bytes,
    len: u64,
    stamp: Stamp,
}

impl Source {
    pub fn open(path: &Path) -> Result<Self, FileError> {
        // Before opening: a pipe would wait for someone to write in it.
        let metadata = fs::metadata(path)?;
        if metadata.is_dir() {
            return Err(FileError::Folder);
        }
        if !can_seek(&metadata) {
            return Err(FileError::NotSeekable);
        }
        let mut file = File::open(path)?;
        let stamp = Stamp::read(&file.metadata()?);
        // The metadata of a disk says zero, and the files of `/proc` cannot go to their end.
        let len = file.seek(SeekFrom::End(0)).unwrap_or(0);
        let (bytes, len) = match len {
            0 => {
                file.seek(SeekFrom::Start(0))?;
                let mut content = Vec::new();
                (&file).take(MAX_UNSIZED).read_to_end(&mut content)?;
                let len = content.len() as u64;
                (Bytes::Memory(content), len)
            }
            len => (Bytes::File(file), len),
        };
        Ok(Source {
            path: path.to_path_buf(),
            bytes,
            len,
            stamp,
        })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn len(&self) -> u64 {
        self.len
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// Whether the file at the same path is another one now. A file that is gone has not changed:
    /// what is on screen is all there is. Neither has one of `/proc`, whose date is always now, nor
    /// a disk.
    pub fn has_changed(&self) -> bool {
        let fixed = self.stamp.len == 0 && self.len > 0;
        !fixed
            && fs::metadata(&self.path).is_ok_and(|metadata| Stamp::read(&metadata) != self.stamp)
    }

    /// Whether the system makes it up when it is read, as the ones of `/proc`.
    pub(crate) fn is_generated(&self) -> bool {
        self.stamp.len == 0 && matches!(&self.bytes, Bytes::Memory(content) if !content.is_empty())
    }

    /// Whether the system lets it be written. It changes nothing.
    pub fn can_write(&self) -> bool {
        !self.is_generated() && File::options().write(true).open(&self.path).is_ok()
    }

    /// Reads `len` bytes from `offset`, or up to the end of the file. A file that is shorter than
    /// when it was opened is an error: what is missing is not invented.
    #[cfg(test)]
    pub(crate) fn read(&self, offset: u64, len: usize) -> io::Result<Vec<u8>> {
        let len = (self.len.saturating_sub(offset)).min(len as u64) as usize;
        let mut buffer = vec![0; len];
        self.read_into(offset, &mut buffer)?;
        Ok(buffer)
    }

    pub(crate) fn read_into(&self, mut offset: u64, mut buffer: &mut [u8]) -> io::Result<()> {
        match &self.bytes {
            Bytes::Memory(content) => {
                let start = usize::try_from(offset).unwrap_or(usize::MAX);
                let end = start.saturating_add(buffer.len());
                let part = content
                    .get(start..end)
                    .ok_or(io::ErrorKind::UnexpectedEof)?;
                buffer.copy_from_slice(part);
            }
            Bytes::File(file) => {
                while !buffer.is_empty() {
                    match read_at(file, buffer, offset) {
                        Ok(0) => return Err(io::ErrorKind::UnexpectedEof.into()),
                        Ok(count) => {
                            buffer = &mut buffer[count..];
                            offset += count as u64;
                        }
                        Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
                        Err(error) => return Err(error),
                    }
                }
            }
        }
        Ok(())
    }
}

#[cfg(unix)]
fn can_seek(metadata: &fs::Metadata) -> bool {
    use std::os::unix::fs::FileTypeExt as _;
    metadata.is_file() || metadata.file_type().is_block_device()
}

#[cfg(not(unix))]
fn can_seek(metadata: &fs::Metadata) -> bool {
    metadata.is_file()
}

/// Reads from a place without moving the file, so several threads can read it at once.
#[cfg(unix)]
fn read_at(file: &File, buffer: &mut [u8], offset: u64) -> io::Result<usize> {
    std::os::unix::fs::FileExt::read_at(file, buffer, offset)
}

#[cfg(windows)]
fn read_at(file: &File, buffer: &mut [u8], offset: u64) -> io::Result<usize> {
    std::os::windows::fs::FileExt::seek_read(file, buffer, offset)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    #[test]
    fn reads_any_part() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("digits");
        fs::write(&path, b"0123456789").unwrap();
        let source = Source::open(&path).unwrap();
        assert_eq!(source.len(), 10);
        assert_eq!(source.read(2, 3).unwrap(), b"234");
        assert_eq!(source.read(8, 100).unwrap(), b"89");
        assert_eq!(source.read(50, 5).unwrap(), b"");
        assert!(!source.has_changed());
        assert!(source.can_write());
        assert!(!source.has_changed(), "asking does not touch it");
    }

    #[test]
    fn an_empty_file_opens() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("empty");
        fs::write(&path, b"").unwrap();
        let source = Source::open(&path).unwrap();
        assert!(source.is_empty());
        assert_eq!(source.read(0, 5).unwrap(), b"");
    }

    #[test]
    fn what_is_not_a_file() {
        let dir = tempfile::tempdir().unwrap();
        let folder = Source::open(dir.path());
        assert!(matches!(folder, Err(FileError::Folder)));
        let missing = Source::open(&dir.path().join("missing"));
        assert!(matches!(missing, Err(FileError::Io(_))));
    }

    #[test]
    fn a_shorter_file_is_an_error() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("shrinks");
        fs::write(&path, [1; 100]).unwrap();
        let source = Source::open(&path).unwrap();
        File::options()
            .write(true)
            .open(&path)
            .unwrap()
            .set_len(10)
            .unwrap();
        assert_eq!(source.read(0, 10).unwrap(), [1; 10]);
        assert!(source.read(0, 100).is_err());
        assert!(source.has_changed());
        fs::remove_file(&path).unwrap();
        assert!(!source.has_changed());
        assert!(!source.can_write());
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn devices_without_an_end_and_files_without_a_size() {
        let zero = Source::open(Path::new("/dev/zero"));
        assert!(matches!(zero, Err(FileError::NotSeekable)));
        let version = Source::open(Path::new("/proc/version")).unwrap();
        assert!(version.read(0, 5).unwrap().starts_with(b"Linux"));
        assert!(!version.has_changed());
    }
}
