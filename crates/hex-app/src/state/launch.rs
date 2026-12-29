//! What the command line, a dialog or a drop asks to open.

use std::ffi::OsString;
use std::path::{Component, Path, PathBuf};

/// Makes the paths absolute, the relative ones from `current`, each one once.
pub fn absolute(paths: &[PathBuf], current: &Path) -> Vec<PathBuf> {
    let mut absolute: Vec<PathBuf> = Vec::new();
    for path in paths {
        let path = without_dots(&current.join(path));
        if !absolute.contains(&path) {
            absolute.push(path);
        }
    }
    absolute
}

/// The paths of the arguments. Other applications may pass `file:///home/ana/My%20file.bin`.
pub fn paths(arguments: &[OsString]) -> Vec<PathBuf> {
    arguments
        .iter()
        .map(
            |argument| match argument.to_string_lossy().strip_prefix("file://") {
                Some(url) => from_url(url),
                None => PathBuf::from(argument),
            },
        )
        .collect()
}

/// The path of a file URL without `file://`. Its host, if any, is this computer.
fn from_url(url: &str) -> PathBuf {
    let path = url.find('/').map_or("/", |slash| &url[slash..]);
    let mut bytes = Vec::with_capacity(path.len());
    let mut rest = path.as_bytes();
    while let [first, tail @ ..] = rest {
        let code = (*first == b'%')
            .then(|| std::str::from_utf8(tail.get(..2)?).ok())
            .flatten()
            .and_then(|code| u8::from_str_radix(code, 16).ok());
        bytes.push(code.unwrap_or(*first));
        rest = match code {
            Some(_) => &tail[2..],
            None => tail,
        };
    }
    let decoded = String::from_utf8_lossy(&bytes).into_owned();
    #[cfg(windows)]
    let decoded = decoded.trim_start_matches('/').replace('/', "\\");
    PathBuf::from(decoded)
}

/// Takes out `.` and `..` without following links.
fn without_dots(path: &Path) -> PathBuf {
    let mut clean = PathBuf::new();
    for part in path.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir => {
                clean.pop();
            }
            part => clean.push(part),
        }
    }
    clean
}

/// The name of a file, or the whole path when it has none.
pub fn name_of(path: &Path) -> String {
    path.file_name().map_or_else(
        || path.display().to_string(),
        |name| name.to_string_lossy().into_owned(),
    )
}

/// The path with `~` in place of the home folder.
pub fn short(path: &Path, home: Option<&Path>) -> String {
    match home.and_then(|home| path.strip_prefix(home).ok()) {
        Some(rest) => Path::new("~").join(rest).display().to_string(),
        None => path.display().to_string(),
    }
}

#[cfg(all(test, unix))]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    #[test]
    fn relative_paths_start_at_the_current_folder() {
        let list = ["a", "./b/../a", "/x/c"].map(PathBuf::from);
        let expected = ["/home/a", "/x/c"].map(PathBuf::from);
        assert_eq!(absolute(&list, Path::new("/home")), expected);
    }

    #[test]
    fn a_file_address_is_a_path() {
        let read = |text: &str| paths(&[text.into()]).remove(0);
        assert_eq!(read("file:///a/My%20file"), Path::new("/a/My file"));
        assert_eq!(read("file://localhost/a/100%"), Path::new("/a/100%"));
        assert_eq!(read("a.bin"), Path::new("a.bin"));
    }

    #[test]
    fn names_and_short_paths() {
        let path = Path::new("/home/ana/data/CLIENTS.DAT");
        assert_eq!(name_of(path), "CLIENTS.DAT");
        assert_eq!(name_of(Path::new("/")), "/");
        let home = Some(Path::new("/home/ana"));
        assert_eq!(short(path, home), "~/data/CLIENTS.DAT");
        assert_eq!(short(path, None), "/home/ana/data/CLIENTS.DAT");
    }
}
