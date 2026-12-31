//! The chapters that are marked in a file. libmpv reads them, as it knows all the ways
//! that formats have to write them.

use std::time::Duration;

use bathynomos_audio_core::book::{Book, File, Mark};
use libmpv2::Mpv;
use libmpv2::events::Event;
use tracing::warn;

use crate::library::{Album, Song};
use crate::track::Track;

/// A server that is slow to answer has given up by then, in seconds.
const PATIENCE: f64 = 30.0;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("libmpv: {0}")]
    Mpv(#[from] libmpv2::Error),
    #[error("the file is not opened in time")]
    TooLate,
}

/// The book that these files make, with the chapters that are marked in them. A file
/// that is not read is a chapter by itself.
pub fn book_of(files: &[Track]) -> Book {
    let files = files.iter().map(|track| {
        let song = track.song();
        let marks = read(&track.address()).unwrap_or_else(|error| {
            warn!(%error, "the chapters of a file are not read");
            Vec::new()
        });
        file_of(song, marks)
    });
    Book::new(files.collect())
}

/// The same before anything is read in them.
pub fn plain_book_of(album: &Album) -> Book {
    let files = album.songs.iter().map(|song| file_of(song, Vec::new()));
    Book::new(files.collect())
}

fn file_of(song: &Song, marks: Vec<Mark>) -> File {
    File {
        id: song.id.clone(),
        title: song.title.clone(),
        length: song.length,
        marks,
    }
}

/// Those of the file at this path or this address, in order.
pub fn read(location: &str) -> Result<Vec<Mark>, Error> {
    let mpv = Mpv::with_initializer(|mpv| {
        mpv.set_option("vid", "no")?;
        mpv.set_option("vo", "null")?;
        mpv.set_option("ao", "null")?;
        mpv.set_option("pause", true)?;
        mpv.set_option("tls-verify", true)
    })?;
    mpv.command("loadfile", &[location])?;
    loop {
        match mpv.wait_event(PATIENCE) {
            Some(Ok(Event::FileLoaded)) => break,
            Some(Ok(_)) => {}
            Some(Err(error)) => return Err(error.into()),
            None => return Err(Error::TooLate),
        }
    }
    let count: i64 = mpv.get_property("chapter-list/count")?;
    let mut marks: Vec<_> = (0..count)
        .filter_map(|index| {
            let start = mpv.get_property::<f64>(&format!("chapter-list/{index}/time"));
            let title = mpv.get_property::<String>(&format!("chapter-list/{index}/title"));
            Some(Mark {
                // The first one of an MP3 is before its sound, which starts a little late.
                start: Duration::try_from_secs_f64(start.ok()?.max(0.0)).ok()?,
                title: title.ok().filter(|it| !it.trim().is_empty()),
            })
        })
        .collect();
    marks.sort_by_key(|mark| mark.start);
    Ok(marks)
}
