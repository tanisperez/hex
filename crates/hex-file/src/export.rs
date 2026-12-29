//! Writing a part of a file in another one.

use std::fs::{self, File};
use std::io;
use std::path::Path;

use thiserror::Error;

use crate::save::{part_path, write_range};
use crate::{Progress, SaveError, Snapshot};

/// Why a selection was not saved.
#[derive(Debug, Error)]
pub enum ExportError {
    #[error(transparent)]
    Io(#[from] io::Error),
    /// A part of a file never takes the place of all of it.
    #[error("it is the file that is open")]
    SameFile,
}

/// Writes `len` bytes from `offset` in `target`. It writes under another name first, so what was in
/// `target` stays when something fails.
pub fn export(
    snapshot: &Snapshot,
    offset: u64,
    len: u64,
    target: &Path,
) -> Result<(), ExportError> {
    let same = match (fs::canonicalize(snapshot.path()), fs::canonicalize(target)) {
        (Ok(open), Ok(target)) => open == target,
        _ => false,
    };
    if same {
        return Err(ExportError::SameFile);
    }
    let part = part_path(target);
    let file = File::create_new(&part)?;
    let end = offset.saturating_add(len).min(snapshot.len());
    let written = write_range(snapshot, offset..end, &file, &Progress::default())
        .map_err(|error| match error {
            SaveError::Io(error) => error,
            error => io::Error::other(error),
        })
        .and_then(|()| file.sync_all());
    drop(file);
    if let Err(error) = written.and_then(|()| fs::rename(&part, target)) {
        // An error of the clean up would hide the real one.
        let _ = fs::remove_file(&part);
        return Err(error.into());
    }
    Ok(())
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;
    use crate::{CHUNK, Source};

    #[test]
    fn a_part_goes_to_another_file() {
        let dir = tempfile::tempdir().unwrap();
        let (path, target) = (dir.path().join("a"), dir.path().join("b"));
        let content: Vec<u8> = (0..CHUNK + 100).map(|place| (place % 251) as u8).collect();
        fs::write(&path, &content).unwrap();
        fs::write(&target, b"before").unwrap();
        let source = Snapshot::from(Source::open(&path).unwrap());
        export(&source, 10, CHUNK as u64 + 5, &target).unwrap();
        assert_eq!(fs::read(&target).unwrap(), content[10..CHUNK + 15]);
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 2, "nothing left");
    }

    #[test]
    fn a_part_never_replaces_the_open_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a");
        fs::write(&path, b"content").unwrap();
        let source = Snapshot::from(Source::open(&path).unwrap());
        let other = dir.path().join(".").join("a");
        let result = export(&source, 0, 2, &other);
        assert!(matches!(result, Err(ExportError::SameFile)));
        assert_eq!(fs::read(&path).unwrap(), b"content");
    }
}
