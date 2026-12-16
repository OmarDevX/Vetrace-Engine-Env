//! Per-player save files, kept apart from the game's assets.
//!
//! [`UserStorage`] is an engine resource. Runtimes insert one pointing at the
//! project's `.vetrace/user` folder (a temporary folder in tests). Rust code
//! reads it from the engine; Lua's `Storage` table is a thin wrapper over the
//! same type, so both languages see the same files with the same rules.
//!
//! Paths are relative, `/`-separated, and may not leave the storage folder.
//! Writes go to a temporary file first and are renamed into place.

use std::io::Write;
use std::path::{Component, Path, PathBuf};

use serde::{de::DeserializeOwned, Serialize};

#[derive(Debug)]
pub enum StorageError {
    /// The path is empty, absolute, or tries to leave the storage folder.
    InvalidPath(String),
    Io(std::io::Error),
    Json(serde_json::Error),
}

impl std::fmt::Display for StorageError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidPath(path) => write!(f, "invalid storage path '{path}': use a relative path inside the save folder"),
            Self::Io(error) => write!(f, "{error}"),
            Self::Json(error) => write!(f, "{error}"),
        }
    }
}

impl std::error::Error for StorageError {}

impl From<std::io::Error> for StorageError {
    fn from(error: std::io::Error) -> Self { Self::Io(error) }
}

impl From<serde_json::Error> for StorageError {
    fn from(error: serde_json::Error) -> Self { Self::Json(error) }
}

pub type StorageResult<T> = Result<T, StorageError>;

#[derive(Clone, Debug)]
pub struct UserStorage {
    root: PathBuf,
}

impl UserStorage {
    pub fn new(root: impl Into<PathBuf>) -> Self { Self { root: root.into() } }

    pub fn root(&self) -> &Path { &self.root }

    /// The full path for `relative`, after checking it stays inside the root.
    pub fn path(&self, relative: &str) -> StorageResult<PathBuf> {
        let invalid = || StorageError::InvalidPath(relative.to_owned());
        if relative.is_empty() || relative.contains('\\') || relative.contains('\0') {
            return Err(invalid());
        }
        let path = Path::new(relative);
        let mut clean = PathBuf::new();
        for component in path.components() {
            match component {
                Component::Normal(part) => clean.push(part),
                Component::CurDir => {}
                _ => return Err(invalid()),
            }
        }
        if clean.as_os_str().is_empty() {
            return Err(invalid());
        }
        Ok(self.root.join(clean))
    }

    pub fn exists(&self, relative: &str) -> StorageResult<bool> {
        Ok(self.path(relative)?.is_file())
    }

    /// `Ok(None)` when the file doesn't exist.
    pub fn read_text(&self, relative: &str) -> StorageResult<Option<String>> {
        let path = self.path(relative)?;
        if !path.is_file() {
            return Ok(None);
        }
        Ok(Some(std::fs::read_to_string(path)?))
    }

    pub fn write_text(&self, relative: &str, contents: &str) -> StorageResult<()> {
        self.write_bytes(relative, contents.as_bytes())
    }

    /// `Ok(None)` when the file doesn't exist; an error if it isn't valid JSON.
    pub fn read_json_value(&self, relative: &str) -> StorageResult<Option<serde_json::Value>> {
        match self.read_text(relative)? {
            Some(text) => Ok(Some(serde_json::from_str(&text)?)),
            None => Ok(None),
        }
    }

    pub fn read_json<T: DeserializeOwned>(&self, relative: &str) -> StorageResult<Option<T>> {
        match self.read_text(relative)? {
            Some(text) => Ok(Some(serde_json::from_str(&text)?)),
            None => Ok(None),
        }
    }

    /// Pretty-printed, like Lua's `Storage.write_json`.
    pub fn write_json<T: Serialize + ?Sized>(&self, relative: &str, value: &T) -> StorageResult<()> {
        let bytes = serde_json::to_vec_pretty(value)?;
        self.write_bytes(relative, &bytes)
    }

    /// Removing a missing file is not an error.
    pub fn remove(&self, relative: &str) -> StorageResult<()> {
        let path = self.path(relative)?;
        if path.exists() {
            std::fs::remove_file(path)?;
        }
        Ok(())
    }

    fn write_bytes(&self, relative: &str, bytes: &[u8]) -> StorageResult<()> {
        let path = self.path(relative)?;
        let parent = path.parent().ok_or_else(|| StorageError::InvalidPath(relative.to_owned()))?;
        std::fs::create_dir_all(parent)?;
        let temporary = path.with_extension("tmp");
        let mut file = std::fs::File::create(&temporary)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);
        #[cfg(windows)]
        if path.exists() {
            std::fs::remove_file(&path)?;
        }
        std::fs::rename(temporary, path)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_and_refuses_escapes() {
        let root = std::env::temp_dir().join(format!("vetrace-user-storage-{}", std::process::id()));
        let storage = UserStorage::new(&root);
        assert!(storage.read_text("game/missing.txt").unwrap().is_none());
        storage.write_text("game/notes.txt", "hi").unwrap();
        assert!(storage.exists("game/notes.txt").unwrap());
        assert_eq!(storage.read_text("./game/notes.txt").unwrap().as_deref(), Some("hi"));
        storage.write_json("game/profile.json", &serde_json::json!({"credits": 5})).unwrap();
        let value = storage.read_json_value("game/profile.json").unwrap().unwrap();
        assert_eq!(value["credits"], 5);
        #[derive(serde::Deserialize)]
        struct Profile { credits: u32 }
        assert_eq!(storage.read_json::<Profile>("game/profile.json").unwrap().unwrap().credits, 5);
        storage.write_text("game/bad.json", "{").unwrap();
        assert!(matches!(storage.read_json_value("game/bad.json"), Err(StorageError::Json(_))));
        storage.remove("game/notes.txt").unwrap();
        storage.remove("game/notes.txt").unwrap();
        assert!(!storage.exists("game/notes.txt").unwrap());
        for bad in ["", "../x", "a/../../x", "/etc/passwd", "a\\b", ".", "a/..", "x\0y"] {
            assert!(matches!(storage.path(bad), Err(StorageError::InvalidPath(_))), "{bad:?}");
        }
        let _ = std::fs::remove_dir_all(root);
    }
}
