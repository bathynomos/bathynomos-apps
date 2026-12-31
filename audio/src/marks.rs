//! The chapters that are marked in a file. libmpv reads them, as it knows all the ways
//! that formats have to write them.

use std::time::Duration;

use bathynomos_audio_core::book::{Book, File, Mark};
use bathynomos_audio_core::library::{Album, Song};
use libmpv2::Mpv;
use libmpv2::events::Event;
use tracing::warn;

use crate::track::{Location, Track};

/// A server that is slow to answer has given up by then, in seconds.
const PATIENCE: f64 = 30.0;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("libmpv: {0}")]
    Mpv(#[from] libmpv2::Error),
    #[error("the file is not opened in time")]
    TooLate,
}

/// What a file tells of itself.
#[derive(Debug, Default, PartialEq)]
pub struct Told {
    /// In order.
    pub marks: Vec<Mark>,
    /// `None` when libmpv does not know it either.
    pub length: Option<Duration>,
}

/// The book that these files make, with the chapters that are marked in them, and whether
/// they were all read. A file that is not is a chapter by itself.
pub fn book_of(files: &[Track]) -> (Book, bool) {
    let mut is_whole = true;
    let files = files.iter().map(|track| {
        let song = track.song();
        let Location::Address(address) = track.location() else {
            return file_of(song);
        };
        let told = read(&address).unwrap_or_else(|error| {
            warn!(%error, "the chapters of a file are not read");
            is_whole = false;
            Told::default()
        });
        File {
            // The tags of some files tell another one.
            length: told.length.unwrap_or(song.length),
            marks: told.marks,
            ..file_of(song)
        }
    });
    let book = Book::new(files.collect());
    (book, is_whole)
}

/// The same before anything is read in them.
pub fn plain_book_of(album: &Album) -> Book {
    let songs = &album.songs;
    let told = songs
        .iter()
        .map(|song| Some((song.in_book.as_ref()?, song)));
    let Some(told) = told.collect::<Option<Vec<_>>>() else {
        return Book::new(songs.iter().map(file_of).collect());
    };
    let length = told.iter().map(|(in_book, _)| in_book.length).max();
    let files = told
        .into_iter()
        .map(|(in_book, song)| (in_book.start, file_of(song)));
    Book::within(files.collect(), length.unwrap_or_default())
}

fn file_of(song: &Song) -> File {
    File {
        id: song.id.clone(),
        title: song.title.clone(),
        length: song.length,
        marks: song
            .in_book
            .as_ref()
            .map_or_else(Vec::new, |it| it.marks.clone()),
    }
}

/// Reads the file at this path or this address.
pub fn read(location: &str) -> Result<Told, Error> {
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
    let length = mpv.get_property::<f64>("duration").ok();
    let length = length.and_then(|it| Duration::try_from_secs_f64(it).ok());
    Ok(Told {
        marks,
        length: length.filter(|it| !it.is_zero()),
    })
}
