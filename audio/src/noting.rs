//! A server that notes what it is told.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use bathynomos_audio_core::downloads::Copies;
use bathynomos_audio_core::library::{Clue, Song};
use bathynomos_audio_core::lyrics::Lyrics;
use bathynomos_audio_core::server::{Moment, Playlist, Result, Row, Server};
use bathynomos_kit::copying::Part;
use bathynomos_kit::http;

use crate::track::{Source, Track};

type Failure = fn() -> http::Error;

/// Notes what it is told, unless it fails.
#[derive(Default)]
pub struct Noting {
    /// Their titles, which are their identifiers too, and why one fails. The
    /// others have one song.
    playlists: Vec<(&'static str, Option<Failure>)>,
    pub failure: Mutex<Option<Failure>>,
    told: Mutex<Vec<(String, Moment)>>,
    listed: Mutex<Vec<(String, bool)>>,
}

impl Noting {
    pub fn with_playlists(playlists: impl Into<Vec<(&'static str, Option<Failure>)>>) -> Self {
        Self {
            playlists: playlists.into(),
            ..Self::default()
        }
    }

    pub fn fail_with(&self, failure: Option<Failure>) {
        *lock(&self.failure) = failure;
    }

    pub fn take_listed(&self) -> Vec<(String, bool)> {
        std::mem::take(&mut lock(&self.listed))
    }

    pub fn take(&self) -> Vec<(String, Moment)> {
        std::mem::take(&mut lock(&self.told))
    }
}

impl Server for Noting {
    fn songs(&self) -> Result<Vec<Song>> {
        Ok(Vec::new())
    }

    fn row(&self, _: Row) -> Result<Vec<Clue>> {
        Ok(Vec::new())
    }

    fn playlists(&self) -> Result<Vec<Playlist>> {
        let playlists = self.playlists.iter().map(|(title, _)| Playlist {
            id: (*title).to_owned(),
            title: (*title).to_owned(),
        });
        Ok(playlists.collect())
    }

    fn playlist(&self, id: &str) -> Result<Vec<Song>> {
        let mut playlists = self.playlists.iter();
        match playlists.find(|(title, _)| *title == id) {
            Some((_, None)) => Ok(vec![Song::default()]),
            Some((_, Some(failure))) => Err(failure().into()),
            None => Err(http::Error::Missing.into()),
        }
    }

    fn list(&self) -> Result<Vec<Song>> {
        Ok(Vec::new())
    }

    fn put_in_list(&self, song: &str, is_in: bool) -> Result<()> {
        if let Some(failure) = *lock(&self.failure) {
            return Err(failure().into());
        }
        lock(&self.listed).push((song.to_owned(), is_in));
        Ok(())
    }

    fn lyrics(&self, _: &str) -> Result<Option<Lyrics>> {
        Ok(None)
    }

    fn cover(&self, _: &str, _: u32) -> Result<Option<Vec<u8>>> {
        Ok(None)
    }

    fn tell_of(&self, song: &str, moment: Moment) -> Result<()> {
        if let Some(failure) = *lock(&self.failure) {
            return Err(failure().into());
        }
        let mut told = lock(&self.told);
        told.push((song.to_owned(), moment));
        Ok(())
    }

    fn address_of(&self, _: &str) -> Option<String> {
        None
    }

    fn part(&self, _: &str, _: u64, _: u64, _: Option<&str>) -> Result<Part> {
        Err(http::Error::Missing.into())
    }
}

fn lock<T>(shared: &Mutex<T>) -> MutexGuard<'_, T> {
    shared.lock().unwrap_or_else(PoisonError::into_inner)
}

pub fn song(server: &Arc<Noting>, id: &str) -> Track {
    let song = Song {
        id: id.to_owned(),
        ..Song::default()
    };
    let server = Arc::clone(server) as Arc<dyn Server>;
    Track::new(song, Source::Server(server, Copies::default(), None))
}
