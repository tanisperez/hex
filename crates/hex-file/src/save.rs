//! Saving a file: over itself when only some bytes are others, and otherwise as a new file that
//! takes its name at the end, so what was there stays when something fails.

use std::fs::{self, File, Metadata};
use std::io::{self, Seek as _, SeekFrom, Write as _};
use std::ops::Range;
use std::path::{Path, PathBuf};

use hex_core::Edits;
use thiserror::Error;

use crate::buffer::Kept;
use crate::{CHUNK, FileError, Progress, Snapshot, Source};

/// The most bytes that are written over the file. With more of them it is written whole.
const MAX_IN_PLACE: u64 = 16 << 20;
/// The largest file with a copy of its original.
pub const MAX_BACKUP: u64 = 1 << 30;

/// Why a file was not saved. What was on the disk is still there.
#[derive(Debug, Error)]
pub enum SaveError {
    #[error(transparent)]
    Io(#[from] io::Error),
    /// Another program has written in the file since it was opened.
    #[error("the file on the disk is another one now")]
    Changed,
    /// The copy of the original could not be made.
    #[error("no copy of the original: {0}")]
    Backup(io::Error),
    /// A disk, or a file of `/proc`: only some bytes of it can change, if any.
    #[error("it is not a file that can be written whole")]
    Fixed,
    #[error("it was stopped")]
    Stopped,
}

impl From<FileError> for SaveError {
    fn from(error: FileError) -> Self {
        match error {
            FileError::Io(error) => SaveError::Io(error),
            FileError::Folder | FileError::NotSeekable => SaveError::Fixed,
        }
    }
}

/// A file that was saved.
#[derive(Debug)]
pub struct Saved {
    pub(crate) source: Source,
    /// What was written over, when it is the same file.
    pub(crate) kept: Option<Kept>,
}

/// The bytes to save, and how.
#[derive(Debug)]
pub struct SavePlan {
    snapshot: Snapshot,
    /// The places to write, when the rest of the file stays as it is.
    places: Option<Vec<Range<u64>>>,
    /// Whether nothing was saved since the file was opened.
    first: bool,
}

impl SavePlan {
    pub(crate) fn new(snapshot: Snapshot, edits: &Edits, first: bool) -> Self {
        SavePlan {
            snapshot,
            places: edits.in_place(MAX_IN_PLACE),
            first,
        }
    }

    /// Saves the file. The first time, `backup` leaves a copy of the original beside it, unless
    /// there is one already.
    pub fn save(self, backup: bool, progress: &Progress) -> Result<Saved, SaveError> {
        let path = self.snapshot.path().to_path_buf();
        if self.snapshot.source().has_changed() {
            return Err(SaveError::Changed);
        }
        if self.snapshot.source().is_generated() {
            return Err(SaveError::Fixed);
        }
        // The file of a link is written, not the link.
        let target = match fs::canonicalize(&path) {
            Ok(target) => target,
            // It is gone: it is written again.
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                let source = write_whole(&self.snapshot, &path, &path, None, progress)?;
                return Ok(Saved { source, kept: None });
            }
            Err(error) => return Err(error.into()),
        };
        let metadata = fs::metadata(&target)?;
        if backup && self.first && metadata.is_file() && metadata.len() <= MAX_BACKUP {
            back_up(&target, &backup_path(&path)).map_err(SaveError::Backup)?;
        }
        match self.places {
            Some(places) => {
                let kept = write_places(&self.snapshot, &places, &target)?;
                Ok(Saved {
                    source: Source::open(&path)?,
                    kept: Some(kept),
                })
            }
            // Another file cannot take the name of a disk.
            None if !metadata.is_file() => Err(SaveError::Fixed),
            None => {
                let source =
                    write_whole(&self.snapshot, &target, &path, Some(&metadata), progress)?;
                Ok(Saved { source, kept: None })
            }
        }
    }

    /// Saves it with another name, or over another file.
    pub fn save_as(self, path: &Path, progress: &Progress) -> Result<Saved, SaveError> {
        let target = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
        let metadata = fs::metadata(&target).ok();
        if metadata.as_ref().is_some_and(|other| !other.is_file()) {
            return Err(SaveError::Fixed);
        }
        let source = write_whole(&self.snapshot, &target, path, metadata.as_ref(), progress)?;
        Ok(Saved { source, kept: None })
    }
}

/// Where the copy of the original of a file goes.
pub fn backup_path(path: &Path) -> PathBuf {
    with_suffix(path, ".bak")
}

fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(suffix);
    name.into()
}

/// The name of a file that is being written.
pub(crate) fn part_path(target: &Path) -> PathBuf {
    with_suffix(target, &format!(".{}.part", std::process::id()))
}

/// Copies the original. One that is there already is older, so it stays.
fn back_up(original: &Path, backup: &Path) -> io::Result<()> {
    if fs::symlink_metadata(backup).is_ok() {
        return Ok(());
    }
    let part = part_path(backup);
    let copied = fs::copy(original, &part).and_then(|_| fs::rename(&part, backup));
    if copied.is_err() {
        // An error of the clean up would hide the real one.
        let _ = fs::remove_file(&part);
    }
    copied
}

/// Writes only some places of the file, and returns what they had.
fn write_places(snapshot: &Snapshot, places: &[Range<u64>], target: &Path) -> io::Result<Kept> {
    // Everything is read before anything is written.
    let mut kept = Kept::with_capacity(places.len());
    let mut new = Kept::with_capacity(places.len());
    for place in places {
        let len = (place.end - place.start) as usize;
        kept.push((place.start, snapshot.read_stored(place.clone())?));
        new.push((place.start, snapshot.read(place.start, len)?));
    }
    let mut file = File::options().write(true).open(target)?;
    let written = write_all(&mut file, &new);
    if written.is_err() {
        // What is left of the original goes back, as far as the disk lets.
        let _ = write_all(&mut file, &kept);
    }
    written.map(|()| kept)
}

fn write_all(file: &mut File, pieces: &Kept) -> io::Result<()> {
    for (offset, bytes) in pieces {
        file.seek(SeekFrom::Start(*offset))?;
        file.write_all(bytes)?;
    }
    file.sync_all()
}

/// Writes all the bytes in another file, which takes the name `target` at the end. It opens as
/// `path`, which may be a link to it.
fn write_whole(
    snapshot: &Snapshot,
    target: &Path,
    path: &Path,
    like: Option<&Metadata>,
    progress: &Progress,
) -> Result<Source, SaveError> {
    let part = part_path(target);
    let file = create_private(&part, like.is_some())?;
    let written = write_range(snapshot, 0..snapshot.len(), &file, progress)
        .and_then(|()| Ok(like.map_or(Ok(()), |like| look_like(&file, like))?))
        .and_then(|()| Ok(file.sync_all()?));
    // Windows does not rename an open file.
    drop(file);
    let written = written.and_then(|()| Ok(fs::rename(&part, target)?));
    if let Err(error) = written {
        let _ = fs::remove_file(&part);
        return Err(error);
    }
    Ok(Source::open(path)?)
}

/// Writes a part of the bytes in a file.
pub(crate) fn write_range(
    snapshot: &Snapshot,
    range: Range<u64>,
    mut file: &File,
    progress: &Progress,
) -> Result<(), SaveError> {
    let mut at = range.start;
    while at < range.end {
        if progress.is_stopped() {
            return Err(SaveError::Stopped);
        }
        let chunk = snapshot.read(at, (range.end - at).min(CHUNK as u64) as usize)?;
        if chunk.is_empty() {
            return Ok(());
        }
        file.write_all(&chunk)?;
        at += chunk.len() as u64;
        progress.set(at - range.start);
    }
    Ok(())
}

/// A new file. `private` keeps it from everyone else until it has the permissions of the one it
/// replaces.
#[cfg_attr(not(unix), allow(unused_variables))]
fn create_private(path: &Path, private: bool) -> io::Result<File> {
    let mut options = File::options();
    options.write(true).create_new(true);
    #[cfg(unix)]
    if private {
        use std::os::unix::fs::OpenOptionsExt as _;
        options.mode(0o600);
    }
    options.open(path)
}

/// Gives a file the owner and the permissions of the one it replaces.
fn look_like(file: &File, like: &Metadata) -> io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::{MetadataExt as _, fchown};
        let now = file.metadata()?;
        if (now.uid(), now.gid()) != (like.uid(), like.gid()) {
            // Only the administrator can give a file away. Changing the owner clears some
            // permissions, so it goes first.
            let _ = fchown(file, Some(like.uid()), Some(like.gid()));
        }
    }
    file.set_permissions(like.permissions())
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use hex_core::{Change, Span};
    use pretty_assertions::assert_eq;
    use tempfile::TempDir;

    use super::*;
    use crate::Buffer;

    fn open(content: &[u8]) -> (TempDir, PathBuf, Buffer) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("file");
        fs::write(&path, content).unwrap();
        let buffer = Buffer::new(Source::open(&path).unwrap());
        (dir, path, buffer)
    }

    fn change(at: u64, removed: u64, added: &[u8]) -> Change {
        Change::new(at, removed, Span::new(added))
    }

    fn save(buffer: &mut Buffer, backup: bool) -> Result<(), SaveError> {
        let saved = buffer.plan().save(backup, &Progress::default())?;
        buffer.saved(saved);
        Ok(())
    }

    fn read(buffer: &Buffer) -> Vec<u8> {
        buffer.snapshot().read(0, 1 << 30).unwrap()
    }

    fn names(dir: &TempDir) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(dir.path())
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }

    #[cfg(unix)]
    fn inode(path: &Path) -> u64 {
        std::os::unix::fs::MetadataExt::ino(&fs::metadata(path).unwrap())
    }

    #[test]
    fn the_changes_are_read_with_the_file() {
        let content: Vec<u8> = (0..CHUNK + 100).map(|place| (place % 251) as u8).collect();
        let (_dir, path, mut buffer) = open(&content);
        let place = CHUNK as u64 - 1;
        buffer.edits.apply(&[change(place, 2, b"abc")], |_| None);
        let mut expected = content.clone();
        expected.splice(CHUNK - 1..CHUNK + 1, *b"abc");
        assert_eq!(read(&buffer), expected);
        assert_eq!(buffer.snapshot().read(place - 1, 3).unwrap()[1..], *b"ab");
        assert_eq!(fs::read(&path).unwrap(), content, "nothing is saved yet");
    }

    #[test]
    fn some_bytes_are_written_over_the_same_file() {
        let (dir, path, mut buffer) = open(b"0123456789");
        #[cfg(unix)]
        let before = inode(&path);
        buffer
            .edits
            .apply(&[change(2, 2, b"ab"), change(9, 1, b"z")], |_| None);
        save(&mut buffer, false).unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"01ab45678z");
        #[cfg(unix)]
        assert_eq!(inode(&path), before);
        assert_eq!(names(&dir), ["file"]);
        assert!(!buffer.edits.is_dirty());
        assert!(!buffer.source().has_changed());
    }

    #[test]
    fn what_was_saved_can_be_undone_and_saved_again() {
        let (_dir, path, mut buffer) = open(b"0123456789");
        // Over itself, then whole, then over itself twice.
        let steps: [(Change, &[u8]); 4] = [
            (change(2, 2, b"ab"), b"01ab456789"),
            (change(5, 0, b"new"), b"01ab4new56789"),
            (change(0, 4, b"wxyz"), b"wxyz4new56789"),
            (change(3, 3, b"..."), b"wxy...ew56789"),
        ];
        for (step, expected) in &steps {
            buffer.edits.apply(std::slice::from_ref(step), |_| None);
            save(&mut buffer, false).unwrap();
            assert_eq!(fs::read(&path).unwrap(), *expected);
        }
        for expected in [steps[2].1, steps[1].1, steps[0].1, b"0123456789"] {
            buffer.edits.undo(|_| None).unwrap();
            assert_eq!(read(&buffer), expected);
        }
        save(&mut buffer, false).unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"0123456789");
        while buffer.edits.redo(|_| None).is_some() {}
        assert_eq!(read(&buffer), steps[3].1);
        save(&mut buffer, false).unwrap();
        assert_eq!(fs::read(&path).unwrap(), steps[3].1);
    }

    #[test]
    fn another_size_writes_another_file_like_the_first() {
        let (dir, path, mut buffer) = open(b"0123456789");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            fs::set_permissions(&path, fs::Permissions::from_mode(0o640)).unwrap();
        }
        buffer.edits.apply(&[change(5, 5, b"")], |_| None);
        save(&mut buffer, false).unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"01234");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            let mode = fs::metadata(&path).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o640);
        }
        assert_eq!(names(&dir), ["file"]);
        // Empty, and with something again.
        buffer.edits.apply(&[change(0, 5, b"")], |_| None);
        save(&mut buffer, false).unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"");
        buffer.edits.apply(&[change(0, 0, b"one")], |_| None);
        save(&mut buffer, false).unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"one");
    }

    #[cfg(unix)]
    #[test]
    fn a_link_stays_a_link() {
        let (dir, path, _) = open(b"0123456789");
        let link = dir.path().join("link");
        std::os::unix::fs::symlink(&path, &link).unwrap();
        let mut buffer = Buffer::new(Source::open(&link).unwrap());
        buffer.edits.apply(&[change(0, 0, b"new ")], |_| None);
        save(&mut buffer, false).unwrap();
        assert!(fs::symlink_metadata(&link).unwrap().is_symlink());
        assert_eq!(fs::read(&path).unwrap(), b"new 0123456789");
        assert_eq!(buffer.source().path(), link);
    }

    #[test]
    fn the_original_is_copied_once() {
        let (dir, path, mut buffer) = open(b"0123456789");
        buffer.edits.apply(&[change(0, 1, b"a")], |_| None);
        save(&mut buffer, true).unwrap();
        buffer.edits.apply(&[change(1, 1, b"b")], |_| None);
        save(&mut buffer, true).unwrap();
        let backup = backup_path(&path);
        assert_eq!(fs::read(&backup).unwrap(), b"0123456789");
        assert_eq!(names(&dir), ["file", "file.bak"]);
        // Opened again, the copy that is there stays.
        let mut again = Buffer::new(Source::open(&path).unwrap());
        again.edits.apply(&[change(2, 1, b"c")], |_| None);
        save(&mut again, true).unwrap();
        assert_eq!(fs::read(&backup).unwrap(), b"0123456789");
        assert_eq!(fs::read(&path).unwrap(), b"abc3456789");
    }

    #[test]
    fn a_file_that_another_program_changed_is_not_written() {
        let (dir, path, mut buffer) = open(b"0123456789");
        buffer.edits.apply(&[change(0, 1, b"a")], |_| None);
        fs::write(&path, b"by another").unwrap();
        fs::write(&path, b"by another one").unwrap();
        assert!(matches!(save(&mut buffer, true), Err(SaveError::Changed)));
        assert_eq!(fs::read(&path).unwrap(), b"by another one");
        assert_eq!(names(&dir), ["file"], "not even a copy");
        assert!(buffer.edits.is_dirty());
    }

    #[test]
    fn a_file_that_is_gone_is_written_again() {
        let (dir, path, mut buffer) = open(b"0123456789");
        buffer.edits.apply(&[change(0, 1, b"a")], |_| None);
        fs::remove_file(&path).unwrap();
        // On Windows an open file is not gone until it is closed.
        if cfg!(unix) {
            save(&mut buffer, true).unwrap();
            assert_eq!(fs::read(&path).unwrap(), b"a123456789");
            assert_eq!(names(&dir), ["file"]);
        }
    }

    #[test]
    fn saved_with_another_name() {
        let (dir, path, mut buffer) = open(b"0123456789");
        buffer.edits.apply(&[change(0, 1, b"a")], |_| None);
        let other = dir.path().join("other");
        fs::write(&other, b"before").unwrap();
        let saved = buffer.plan().save_as(&other, &Progress::default()).unwrap();
        buffer.saved(saved);
        assert_eq!(fs::read(&other).unwrap(), b"a123456789");
        assert_eq!(fs::read(&path).unwrap(), b"0123456789");
        assert_eq!(buffer.source().path(), other);
        buffer.edits.undo(|_| None).unwrap();
        assert_eq!(read(&buffer), b"0123456789");
    }

    #[test]
    fn a_stopped_save_leaves_the_file() {
        let (dir, path, mut buffer) = open(b"0123456789");
        buffer.edits.apply(&[change(0, 0, b"a")], |_| None);
        let progress = Progress::default();
        progress.stop();
        let stopped = buffer.plan().save(false, &progress);
        assert!(matches!(stopped, Err(SaveError::Stopped)));
        assert_eq!(fs::read(&path).unwrap(), b"0123456789");
        assert_eq!(names(&dir), ["file"]);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_file_of_the_system_is_not_replaced() {
        let mut buffer = Buffer::new(Source::open(Path::new("/proc/version")).unwrap());
        assert!(!buffer.source().can_write());
        buffer.edits.apply(&[change(0, 1, b"a")], |_| None);
        assert!(matches!(save(&mut buffer, true), Err(SaveError::Fixed)));
    }
}
