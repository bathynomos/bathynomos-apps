//! The songs copied from the server, to listen to them without it.

mod place;

use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::Arc;
use std::{fs, io};

use hearth_kit::copying::{Halt, Part};
pub use hearth_kit::downloads::Progress;
use hearth_kit::downloads::{self, Content, Going, State};
use hearth_kit::{files, http};
use serde::{Deserialize, Serialize};
use tracing::warn;

use crate::covers::WIDEST;
use crate::library::Song;
use crate::linking::Trouble;
use crate::lyrics::Lyrics;
use crate::records::Listing;
use crate::server::account::Account;
use crate::server::{Error, Server};
use place::{Place, safe};

/// What is remembered of a song.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Copied {
    song: Song,
    /// The name of its file, which several songs can share.
    cover: Option<String>,
}

#[derive(Clone)]
struct Listener {
    account: Account,
    place: Place,
    server: Arc<dyn Server>,
}

impl PartialEq for Listener {
    fn eq(&self, other: &Self) -> bool {
        self.account == other.account
    }
}

struct Songs;

impl Content for Songs {
    type What = Copied;
    type Owner = Listener;

    const FILE: &'static str = place::SONG;

    fn id(what: &Copied) -> &str {
        &what.song.id
    }

    fn home(listener: &Listener) -> Option<PathBuf> {
        Some(listener.place.home())
    }

    fn all(listener: &Listener) -> Option<PathBuf> {
        Some(listener.place.songs())
    }

    fn place(listener: &Listener, song: &str) -> Option<PathBuf> {
        Some(listener.place.song(song))
    }

    /// What the server cannot give is left out.
    fn gather(going: &Going<'_, Self>, listener: &Listener, what: &mut Copied) -> Result<(), Halt> {
        if let Some(words) = given(listener.server.lyrics(&what.song.id))? {
            files::keep(&going.directory().join(place::WORDS), &words)?;
        }
        going.go_on()?;
        what.cover = match &what.song.cover {
            Some(name) => gather_cover(going, listener, name)?,
            None => None,
        };
        Ok(())
    }

    fn part(
        listener: &Listener,
        song: &str,
        start: u64,
        length: u64,
        version: Option<&str>,
    ) -> Result<Part, Halt> {
        let part = listener.server.part(song, start, length, version);
        part.map_err(halt)
    }

    /// Removes the covers that no song has any more.
    fn tidy(listener: &Listener, left: Vec<Copied>) -> io::Result<()> {
        let covers: HashSet<_> = left.into_iter().filter_map(|it| it.cover).collect();
        let entries = match fs::read_dir(listener.place.covers()) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
            entries => entries?,
        };
        for cover in entries {
            let cover = cover?;
            let name = cover.file_name();
            if name.to_str().is_none_or(|name| !covers.contains(name)) {
                fs::remove_file(cover.path())?;
            }
        }
        Ok(())
    }
}

/// The file of a cover, which other songs of the album may have already. A server can
/// give each song a name of its own for the same one.
fn gather_cover(
    going: &Going<'_, Songs>,
    listener: &Listener,
    name: &str,
) -> Result<Option<String>, Halt> {
    let known = going.read(|state| cover_in(state, name));
    if known.is_some() {
        return Ok(known);
    }
    let Some(picture) = given(listener.server.cover(name, WIDEST))? else {
        return Ok(None);
    };
    let file = safe(&picture);
    files::replace(&listener.place.cover(&file), &picture)?;
    Ok(Some(file))
}

fn cover_in(state: &State<Songs>, name: &str) -> Option<String> {
    let has_it = |it: &&Copied| it.cover.is_some() && it.song.cover.as_deref() == Some(name);
    state.any().find(has_it)?.cover.clone()
}

/// What goes with a song: `None` when it has none or when the server fails to give it,
/// but an error when it may give it later.
fn given<T>(read: Result<Option<T>, Error>) -> Result<Option<T>, Halt> {
    match read {
        Err(
            error @ (Error::Failed { .. }
            | Error::Http(http::Error::Failed(_) | http::Error::Missing)),
        ) => {
            warn!(%error, "something that goes with a song is missing");
            Ok(None)
        }
        read => read.map_err(halt),
    }
}

fn halt(error: Error) -> Halt {
    if Trouble::from(&error).is_of_account() {
        Halt::Refused
    } else {
        error.into()
    }
}

/// A song to play without the server.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Copy {
    pub file: PathBuf,
    words: PathBuf,
}

impl Copy {
    pub fn lyrics(&self) -> io::Result<Option<Lyrics>> {
        files::read(&self.words)
    }
}

/// What is here, for all those who play it or show it.
#[derive(Clone, Default)]
pub struct Copies {
    /// Has a directory for each listener.
    directory: PathBuf,
    songs: downloads::Copies<Songs>,
}

impl Copies {
    /// `None` until the song is whole.
    pub fn of(&self, song: &str) -> Option<Copy> {
        let directory = self.songs.read(|state| {
            let listener = state.owner()?;
            state.is_whole(song).then(|| listener.place.song(song))
        })?;
        Some(Copy {
            file: directory.join(place::SONG),
            words: directory.join(place::WORDS),
        })
    }

    /// The file of the [cover](Song::cover) with this name.
    pub fn cover(&self, name: &str) -> Option<PathBuf> {
        self.songs
            .read(|state| Some(state.owner()?.place.cover(&cover_in(state, name)?)))
    }

    /// How far these songs are, together; `None` unless all were asked for.
    pub fn progress<'a>(&self, songs: impl IntoIterator<Item = &'a str>) -> Option<Progress> {
        self.songs.read(|state| state.progress_together(songs))
    }

    /// Those of this listener that are whole, the last asked for first.
    pub fn songs(&self, account: &Account) -> Vec<Song> {
        self.whole(account, Clone::clone)
    }

    /// The identifiers of [`Self::songs`].
    pub fn ids(&self, account: &Account) -> Vec<String> {
        self.whole(account, |song| song.id.clone())
    }

    fn whole<T>(&self, account: &Account, read: impl Fn(&Song) -> T) -> Vec<T> {
        let place = self.place_of(account);
        self.songs.read(|state| {
            if state.owner().is_none_or(|it| it.place != place) {
                return Vec::new();
            }
            state.last_whole().map(|it| read(&it.song)).collect()
        })
    }

    /// Changes each time that [`Self::songs`] does.
    pub fn edition(&self) -> u64 {
        self.songs.read(State::edition)
    }

    /// Those that the server gave, to have them without it.
    pub fn keep_playlists(&self, account: &Account, playlists: Vec<Listing>) {
        let kept_in = self.place_of(account).playlists();
        self.songs.write(move || files::keep(&kept_in, &playlists));
    }

    /// The last that the server gave to this listener.
    pub fn playlists(&self, account: &Account) -> Vec<Listing> {
        let kept = files::read(&self.place_of(account).playlists());
        let kept = kept.unwrap_or_else(|error| {
            warn!(%error, "the playlists that were kept are not read");
            None
        });
        kept.unwrap_or_default()
    }

    fn place_of(&self, account: &Account) -> Place {
        Place::new(&self.directory, &account.listener())
    }
}

pub struct Downloads {
    copies: Copies,
    songs: downloads::Downloads<Songs>,
}

impl Downloads {
    /// Calls `report`, from another thread, when what is told here has changed.
    pub fn new(directory: PathBuf, report: impl Fn() + Send + Sync + 'static) -> io::Result<Self> {
        let songs = downloads::Downloads::new(report)?;
        let copies = Copies {
            directory,
            songs: songs.copies().clone(),
        };
        Ok(Self { copies, songs })
    }

    pub fn copies(&self) -> &Copies {
        &self.copies
    }

    /// Tells of the downloads of this listener, once they are read, and goes on with
    /// those that are not whole.
    pub fn be(&self, account: Option<&Account>) {
        self.songs.be(account.map(|account| Listener {
            account: account.clone(),
            place: self.copies.place_of(account),
            server: account.open(),
        }));
    }

    /// Copies these songs, in this order.
    pub fn add(&self, songs: Vec<Song>) {
        let songs = songs.into_iter();
        self.songs
            .add(songs.map(|song| Copied { song, cover: None }));
    }

    pub fn remove(&self, songs: HashSet<String>) {
        self.songs.remove(songs);
    }

    /// The server is back.
    pub fn resume(&self) {
        self.songs.resume();
    }
}
