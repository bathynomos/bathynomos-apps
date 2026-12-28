//! The applications that this repository makes.

use std::path::{Path, PathBuf};

use clap::ValueEnum;

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum Application {
    #[value(name = "bathynomos-cinema")]
    Cinema,
    #[value(name = "bathynomos-music")]
    Music,
    #[value(name = "bathynomos-reader")]
    Reader,
}

impl Application {
    pub fn name(self) -> &'static str {
        match self {
            Self::Cinema => "bathynomos-cinema",
            Self::Music => "bathynomos-music",
            Self::Reader => "bathynomos-reader",
        }
    }

    pub fn directory(self, root: &Path) -> PathBuf {
        match self {
            Self::Cinema => root.to_owned(),
            Self::Music => root.join("music"),
            Self::Reader => root.join("reader"),
        }
    }

    /// What its programs hold that others made, with their licences.
    pub fn assets(self, root: &Path) -> Option<PathBuf> {
        match self {
            Self::Cinema => Some(root.join("assets")),
            Self::Music => None,
            Self::Reader => Some(root.join("reader/core/assets")),
        }
    }

    /// The programs that it starts, which it looks for beside its own.
    pub fn helpers(self) -> &'static [&'static str] {
        match self {
            Self::Cinema | Self::Music => &[],
            Self::Reader => &["bathynomos-reader-pdf"],
        }
    }
}
