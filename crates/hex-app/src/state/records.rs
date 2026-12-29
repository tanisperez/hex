//! The record length of each file, so a file opens as it was read the last time, in
//! `<config dir>/hex/records.toml`. Only the files whose length was changed are there. Errors are
//! only logged.

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::config::config_dir;

const RECORDS_FILE: &str = "records.toml";
/// How many files are remembered.
const MAX_FILES: usize = 200;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Entry {
    path: PathBuf,
    length: u32,
}

/// The lengths, the last one changed first.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Records {
    #[serde(default)]
    files: Vec<Entry>,
}

impl Records {
    pub fn length(&self, path: &Path) -> Option<u32> {
        let entry = self.files.iter().find(|entry| entry.path == path)?;
        (entry.length > 0).then_some(entry.length)
    }

    pub fn set(&mut self, path: &Path, length: u32) {
        self.files.retain(|entry| entry.path != path);
        let path = path.to_path_buf();
        self.files.insert(0, Entry { path, length });
        self.files.truncate(MAX_FILES);
    }
}

pub fn load() -> Records {
    config_dir()
        .and_then(|base| fs::read_to_string(base.join(RECORDS_FILE)).ok())
        .and_then(|text| {
            toml::from_str(&text)
                .map_err(|error| log::warn!("ignoring {RECORDS_FILE}: {error}"))
                .ok()
        })
        .unwrap_or_default()
}

/// Blocking: call it in the background.
pub fn save(records: &Records) {
    let Some(base) = config_dir() else {
        return;
    };
    let result = toml::to_string(records)
        .map_err(|error| error.to_string())
        .and_then(|text| {
            fs::create_dir_all(&base).map_err(|error| error.to_string())?;
            fs::write(base.join(RECORDS_FILE), text).map_err(|error| error.to_string())
        });
    if let Err(error) = result {
        log::warn!("cannot save {RECORDS_FILE}: {error}");
    }
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    #[test]
    fn each_file_has_its_length() {
        let mut records = Records::default();
        for number in 0..300 {
            records.set(Path::new(&format!("/f{number}")), number + 1);
        }
        records.set(Path::new("/f299"), 133);
        assert_eq!(records.length(Path::new("/f299")), Some(133));
        assert_eq!(records.length(Path::new("/f0")), None, "too old");
        assert_eq!(records.files.len(), MAX_FILES);
        let text = toml::to_string(&records).unwrap_or_default();
        assert_eq!(toml::from_str(&text), Ok(records));
    }
}
