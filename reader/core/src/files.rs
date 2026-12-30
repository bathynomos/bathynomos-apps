//! Where the application keeps its files, and the room that is left for them.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use bathynomos_kit::covers::{self, AccountCovers, Covers};
use bathynomos_kit::files;
use tracing::warn;

const APPLICATION: &str = "bathynomos-reader";
/// In bytes: what is left free on the device, for all that the system writes.
const RESERVE: u64 = 1 << 29;
/// What the covers of the drives take at most, in bytes: more than a thousand.
const MOST_OF_DRIVES: u64 = 256 << 20;

/// Where what must last is kept. `None` without a home.
pub fn state() -> Option<PathBuf> {
    files::state(APPLICATION)
}

/// Where the books are kept that are read without their server.
pub fn data() -> Option<PathBuf> {
    files::data(APPLICATION)
}

/// What can be fetched again.
pub fn cache() -> Option<PathBuf> {
    files::cache(APPLICATION)
}

/// Keeps the covers of the servers in this directory, which can be fetched again;
/// without them when it cannot be used.
pub fn covers(directory: PathBuf) -> Option<Arc<Covers>> {
    open_covers(directory, covers::MOST)
}

/// The same for those of the books on the drives.
pub fn covers_of_drives(directory: PathBuf) -> Option<Arc<AccountCovers>> {
    let covers = open_covers(directory, MOST_OF_DRIVES)?;
    Some(covers.of("drives"))
}

fn open_covers(directory: PathBuf, most: u64) -> Option<Arc<Covers>> {
    Covers::open(directory, most)
        .inspect_err(|error| warn!(%error, "no cover can be kept on this device"))
        .ok()
}

/// How much is free there, in bytes, even before the directory is made.
pub fn room(directory: &Path) -> io::Result<u64> {
    let there = directory.ancestors().find(|it| it.exists());
    let there = rustix::fs::statvfs(there.unwrap_or(directory))?;
    Ok(there.f_bavail.saturating_mul(there.f_frsize))
}

/// What the files of this directory take, in bytes.
pub fn size(directory: &Path) -> io::Result<u64> {
    let mut size = 0;
    for entry in directory.read_dir()? {
        size += entry?.metadata()?.len();
    }
    Ok(size)
}

/// Fails when a file of this length would leave too little room there.
pub fn make_sure_of_room(directory: &Path, length: u64) -> io::Result<()> {
    if room(directory)? < length.saturating_add(RESERVE) {
        return Err(io::ErrorKind::StorageFull.into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_room_is_told_before_the_directory_is_made() -> io::Result<()> {
        let place = tempfile::tempdir()?;
        assert!(room(&place.path().join("downloads/books"))? > 0);
        Ok(())
    }
}
