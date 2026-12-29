//! Writing a part of a file in another one.

use std::fs::{self, File};
use std::io::{self, Write as _};
use std::path::Path;

use thiserror::Error;

use crate::{CHUNK, Source};

/// Why a selection was not saved.
#[derive(Debug, Error)]
pub enum ExportError {
    #[error(transparent)]
    Io(#[from] io::Error),
    /// Hex never changes the files it shows.
    #[error("it is the file that is open")]
    SameFile,
}

/// Writes `len` bytes from `offset` in `target`. It writes under another name first, so what was in
/// `target` stays when something fails.
pub fn export(source: &Source, offset: u64, len: u64, target: &Path) -> Result<(), ExportError> {
    let same = match (fs::canonicalize(source.path()), fs::canonicalize(target)) {
        (Ok(open), Ok(target)) => open == target,
        _ => false,
    };
    if same {
        return Err(ExportError::SameFile);
    }
    let mut name = target.as_os_str().to_owned();
    name.push(format!(".{}.part", std::process::id()));
    let part = Path::new(&name);
    let file = File::create_new(part)?;
    let written = write(source, offset, len, file).and_then(|()| fs::rename(part, target));
    if let Err(error) = written {
        // An error of the clean up would hide the real one.
        let _ = fs::remove_file(part);
        return Err(error.into());
    }
    Ok(())
}

fn write(source: &Source, offset: u64, len: u64, mut file: File) -> io::Result<()> {
    let end = offset.saturating_add(len).min(source.len());
    let mut at = offset;
    while at < end {
        let chunk = source.read(at, (end - at).min(CHUNK as u64) as usize)?;
        file.write_all(&chunk)?;
        at += chunk.len() as u64;
    }
    file.sync_all()
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    #[test]
    fn a_part_goes_to_another_file() {
        let dir = tempfile::tempdir().unwrap();
        let (path, target) = (dir.path().join("a"), dir.path().join("b"));
        let content: Vec<u8> = (0..CHUNK + 100).map(|place| (place % 251) as u8).collect();
        fs::write(&path, &content).unwrap();
        fs::write(&target, b"before").unwrap();
        let source = Source::open(&path).unwrap();
        export(&source, 10, CHUNK as u64 + 5, &target).unwrap();
        assert_eq!(fs::read(&target).unwrap(), content[10..CHUNK + 15]);
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 2, "nothing left");
    }

    #[test]
    fn the_open_file_is_never_written() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a");
        fs::write(&path, b"content").unwrap();
        let source = Source::open(&path).unwrap();
        let other = dir.path().join(".").join("a");
        let result = export(&source, 0, 2, &other);
        assert!(matches!(result, Err(ExportError::SameFile)));
        assert_eq!(fs::read(&path).unwrap(), b"content");
    }
}
