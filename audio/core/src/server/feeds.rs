//! The podcasts, as a server gives its music: each file is where its feed says.

use std::io;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use bathynomos_kit::copying::Part;
use bathynomos_kit::http;
use jiff::Timestamp;
use tracing::warn;
use ureq::Agent;
use url::Url;
use uuid::Uuid;

use super::scoped::{Scoped, outside, scope_of};
use super::{
    Error, Moment, Playlist, Result, Row, Server, is_picture, is_said, picture, without_address,
};
use crate::book::Mark;
use crate::feed::{self, Episode};
use crate::library::{Clue, InBook, Kind, Song};
use crate::lyrics::Lyrics;
use crate::podcasts::{Podcast, Podcasts};

/// The scope of what they name, where that of another server is its owner.
pub const OWNER: &str = "podcasts";

/// Those that the listener follows, for all those who show, play or copy them.
pub struct Feeds {
    podcasts: Mutex<Podcasts>,
    agent: Agent,
}

/// A podcast that the listener follows, without its episodes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Show {
    /// The [shelf](Song::shelf) of its episodes.
    pub shelf: String,
    pub title: String,
    pub author: Option<String>,
    pub about: String,
    /// The name of its [cover](Song::cover).
    pub cover: Option<String>,
    pub is_serial: bool,
    pub followed: Timestamp,
}

/// What came of reading the podcasts again.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Renewal {
    pub is_new: bool,
    /// Those whose server gives nothing for now.
    pub absent: Vec<Uuid>,
}

/// The same in every run, and good for a name of a file.
fn name_of(episode: &Episode) -> String {
    Uuid::new_v5(&Uuid::NAMESPACE_URL, episode.id.as_bytes()).to_string()
}

/// What an episode is as a song.
fn song(podcast: &Podcast, episode: &Episode) -> Song {
    let feed = &podcast.feed;
    let cover = episode.cover.as_ref().or(feed.cover.as_ref());
    Song {
        id: format!("{}/{}", podcast.id, name_of(episode)),
        kind: Kind::Episode,
        title: episode.title.clone(),
        artist: feed.author.clone(),
        album: Some(feed.title.clone()),
        album_artist: feed.author.clone(),
        length: episode.length,
        cover: cover.map(ToString::to_string),
        shelf: podcast.id.to_string(),
        published: episode.published,
        // Without any, they are to be looked for.
        in_book: (!episode.marks.is_empty()).then(|| InBook {
            marks: episode.marks.clone(),
            start: std::time::Duration::ZERO,
            length: episode.length,
        }),
        ..Song::default()
    }
}

impl Feeds {
    /// What is known of them is kept in this directory.
    pub fn open(directory: PathBuf) -> Self {
        Self {
            podcasts: Mutex::new(Podcasts::open(directory)),
            agent: http::agent(),
        }
    }

    /// Those that the listener follows, by their titles, with the names of
    /// [`Self::server`].
    pub fn shows(&self) -> Vec<Show> {
        let podcasts = self.lock();
        let shows = podcasts.all().iter().map(|podcast| {
            let feed = &podcast.feed;
            Show {
                shelf: outside(OWNER, &podcast.id.to_string()),
                title: feed.title.clone(),
                author: feed.author.clone(),
                about: feed.about.clone(),
                cover: feed.cover.as_ref().map(|it| outside(OWNER, it.as_str())),
                is_serial: feed.is_serial,
                followed: podcast.followed,
            }
        });
        shows.collect()
    }

    /// The podcast at this address, as someone types it.
    pub fn find(&self, address: &str) -> http::Result<Podcast> {
        Podcast::find(&self.agent, address)
    }

    /// Follows a podcast, and gives its [shelf](Show::shelf).
    pub fn follow(&self, podcast: Podcast) -> io::Result<String> {
        let id = self.lock().follow(podcast)?;
        Ok(outside(OWNER, &id.to_string()))
    }

    pub fn leave(&self, podcast: Uuid) -> io::Result<()> {
        self.lock().leave(podcast)
    }

    pub fn ids(&self) -> Vec<Uuid> {
        self.lock().all().iter().map(|it| it.id).collect()
    }

    /// Learns what is new in each of these.
    pub fn renew(&self, podcasts: &[Uuid]) -> Renewal {
        let mut renewal = Renewal::default();
        for &id in podcasts {
            let Some(mut podcast) = self.lock().get(id).cloned() else {
                continue;
            };
            match podcast.renew(&self.agent) {
                Ok(is_new) => renewal.is_new |= is_new,
                Err(error) => {
                    warn!(%error, "a podcast is not read again");
                    renewal.absent.extend(error.is_absence().then_some(id));
                    continue;
                }
            }
            if let Err(error) = self.lock().learn(podcast) {
                warn!(%error, "what is new in a podcast is not kept");
            }
        }
        renewal
    }

    /// What names them outside.
    pub fn server(self: &Arc<Self>) -> Arc<dyn Server> {
        Arc::new(Scoped::new(Arc::clone(self), OWNER.to_owned()))
    }

    fn episode<T>(&self, song: &str, read: impl FnOnce(&Episode) -> Option<T>) -> Result<T> {
        let find = || {
            let (podcast, name) = song.split_once('/')?;
            let podcasts = self.lock();
            let podcast = podcasts.get(podcast.parse().ok()?)?;
            let mut episodes = podcast.feed.episodes.iter();
            read(episodes.find(|it| name_of(it) == name)?)
        };
        Ok(find().ok_or(http::Error::Missing)?)
    }

    fn lock(&self) -> MutexGuard<'_, Podcasts> {
        self.podcasts.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// The podcast of a song, or of a [shelf](Song::shelf), as they are named outside.
pub fn podcast_of(name: &str) -> Option<Uuid> {
    let scope = scope_of(name).filter(|it| *it == OWNER)?;
    name[scope.len() + 1..].split('/').next()?.parse().ok()
}

impl Server for Arc<Feeds> {
    fn songs(&self) -> Result<Vec<Song>> {
        let podcasts = self.lock();
        let songs = podcasts.all().iter().flat_map(|podcast| {
            let episodes = podcast.feed.episodes.iter();
            episodes.map(move |episode| song(podcast, episode))
        });
        Ok(songs.collect())
    }

    fn row(&self, _: Row) -> Result<Vec<Clue>> {
        Ok(Vec::new())
    }

    fn playlists(&self) -> Result<Vec<Playlist>> {
        Ok(Vec::new())
    }

    fn playlist(&self, _: &str) -> Result<Vec<Song>> {
        Ok(Vec::new())
    }

    fn list(&self) -> Result<Vec<Song>> {
        Ok(Vec::new())
    }

    fn put_in_list(&self, _: &str, _: bool) -> Result<()> {
        Ok(())
    }

    fn lyrics(&self, _: &str) -> Result<Option<Lyrics>> {
        Ok(None)
    }

    /// Its name is its address.
    fn cover(&self, name: &str, _: u32) -> Result<Option<Vec<u8>>> {
        match self.agent.get(name).call().map_err(without_address) {
            Ok(answer) if is_picture(&answer) => Ok(Some(picture(answer)?)),
            Ok(_) | Err(http::Error::Missing) => Ok(None),
            Err(error) => Err(error.into()),
        }
    }

    fn marks(&self, song: &str) -> Result<Option<Vec<Mark>>> {
        // One that was copied may have left its feed.
        let address = self.episode(song, |it| it.chapters.clone());
        let ask = |address: Url| {
            let answer = self.agent.get(address.as_str()).call();
            Ok(http::read_whole(answer.map_err(without_address)?)?)
        };
        let told = match address.and_then(ask) {
            Err(Error::Http(http::Error::Missing)) => return Ok(None),
            told => told?,
        };
        let marks = feed::chapters(&told).map_err(ureq::Error::Json);
        Ok(Some(marks.map_err(http::Error::from)?))
    }

    fn tell_of(&self, _: &str, _: Moment) -> Result<()> {
        Ok(())
    }

    fn address_of(&self, song: &str) -> Option<String> {
        let address = self.episode(song, |it| Some(it.sound.as_ref()?.to_string()));
        address.ok()
    }

    fn part(&self, song: &str, start: u64, length: u64, version: Option<&str>) -> Result<Part> {
        let address = self.episode(song, |it| it.sound.clone())?;
        let request = self.agent.get(address.as_str());
        let answer = Part::request(request, start, length, version).call();
        let answer = answer.map_err(without_address)?;
        if is_said(&answer) {
            return Err(http::Error::AnotherServer.into());
        }
        Ok(answer.try_into()?)
    }
}
