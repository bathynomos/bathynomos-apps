//! Where the copies of a listener are on the disk.

use std::path::{Path, PathBuf};

use uuid::Uuid;

pub const SONG: &str = "song";
pub const WORDS: &str = "words.json";

/// The directory of a listener. No name of the server is used there, as it could lead
/// out of it: each gives another one, which some disks do not take for the same as
/// one with other capitals.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Place(PathBuf);

impl Place {
    pub fn new(directory: &Path, listener: &str) -> Self {
        Self(directory.join(safe(listener.as_bytes())))
    }

    pub fn home(&self) -> PathBuf {
        self.0.clone()
    }

    /// Has a directory for each song.
    pub fn songs(&self) -> PathBuf {
        self.0.join("songs")
    }

    pub fn song(&self, id: &str) -> PathBuf {
        self.songs().join(safe(id.as_bytes()))
    }

    pub fn covers(&self) -> PathBuf {
        self.0.join("covers")
    }

    pub fn cover(&self, file: &str) -> PathBuf {
        self.covers().join(file)
    }

    pub fn playlists(&self) -> PathBuf {
        self.0.join("playlists.json")
    }
}

/// Whether this directory is one that a [`Place`] has.
pub fn is_of_listener(directory: &Path) -> bool {
    let name = directory.file_name().and_then(|name| name.to_str());
    name.is_some_and(|name| Uuid::parse_str(name).is_ok())
}

/// A name for a file, always the same for the same content.
pub fn safe(content: &[u8]) -> String {
    Uuid::new_v5(&Uuid::NAMESPACE_URL, content).to_string()
}
