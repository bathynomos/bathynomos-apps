//! The songs copied from the servers, to listen to them without those.

mod place;

use std::cmp::Reverse;
use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::{fs, io};

use bathynomos_kit::copying::{self, Halt, Part};
pub use bathynomos_kit::downloads::Progress;
use bathynomos_kit::downloads::{self, Content, Going, State, Underway};
use bathynomos_kit::network::MobileData;
use bathynomos_kit::servers::{Account as _, Servers};
use bathynomos_kit::{files, http};
use serde::{Deserialize, Serialize};
use tracing::warn;

use crate::library::Song;
use crate::listing::Listing;
use crate::lyrics::Lyrics;
use crate::server::account::{Account, KEPT};
use crate::server::feeds::{self, Feeds};
use crate::server::keys::Keyring;
use crate::server::scoped::scope_of;
use crate::server::{Error, Server, Trouble};
use place::{Place, safe};

/// The directory of the keys of the servers.
const KEYS: &str = "keys";
/// That of the podcasts which the listener follows.
const PODCASTS: &str = "podcasts";

/// What is remembered of a song.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Copied {
    song: Song,
    /// The name of its file, which several songs can share.
    cover: Option<String>,
}

#[derive(Clone)]
struct Listener {
    /// `None` for the podcasts, which are of no server.
    account: Option<Account>,
    place: Place,
    server: Arc<dyn Server>,
    /// The most that a cover is wide, in pixels.
    cover_width: u32,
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
    let Some(picture) = given(listener.server.cover(name, listener.cover_width))? else {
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

/// A song that was asked for, whole or not.
#[derive(Debug, Clone, PartialEq)]
pub struct Download {
    pub song: Song,
    pub progress: Progress,
    /// The listener has it wait.
    pub is_paused: bool,
    /// In bytes, once it is known.
    pub size: Option<u64>,
}

type OfServer = downloads::Copies<Songs>;

/// What is here, for all those who play it or show it.
#[derive(Clone, Default)]
pub struct Copies {
    /// Has a directory for each listener.
    directory: PathBuf,
    /// Those of each server, by the owner of its account.
    each: Arc<Mutex<Vec<(String, OfServer)>>>,
}

impl Copies {
    fn each(&self) -> Vec<(String, OfServer)> {
        lock(&self.each).clone()
    }

    fn of_owner(&self, owner: &str) -> Option<OfServer> {
        let each = lock(&self.each);
        let copies = each.iter().find(|(it, _)| it == owner);
        copies.map(|(_, copies)| copies.clone())
    }

    /// Those of the server that gives something this name.
    fn of_server(&self, name: &str) -> Option<OfServer> {
        self.of_owner(scope_of(name)?)
    }

    /// `None` until the song is whole.
    pub fn of(&self, song: &str) -> Option<Copy> {
        let directory = self.of_server(song)?.read(|state| {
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
        self.of_server(name)?
            .read(|state| Some(state.owner()?.place.cover(&cover_in(state, name)?)))
    }

    /// How far these songs are, together; `None` unless all were asked for.
    pub fn progress<'a>(&self, songs: impl IntoIterator<Item = &'a str>) -> Option<Progress> {
        let mut parts = Vec::new();
        for (owner, songs) in by_server(songs, |song| song) {
            let count = songs.len();
            let part = self.of_owner(&owner)?;
            parts.push((part.read(|state| state.progress_together(songs))?, count));
        }
        together(&parts)
    }

    /// All those that were asked for, in their order.
    pub fn all(&self) -> Vec<Download> {
        let mut all = Vec::new();
        for (_, copies) in self.each() {
            copies.read(|state| {
                all.extend(state.all().filter_map(|it| {
                    let id = &it.song.id;
                    let download = Download {
                        song: it.song.clone(),
                        progress: state.progress(id)?,
                        is_paused: state.is_paused(id),
                        size: state.size(id),
                    };
                    Some((state.turn(id), download))
                }));
            });
        }
        all.sort_by_key(|(turn, _)| *turn);
        all.into_iter().map(|(_, download)| download).collect()
    }

    /// The identifiers of those that are to come, the next ones first. Each server has
    /// an order of its own.
    pub fn queue(&self) -> Vec<String> {
        let mut queue = Vec::new();
        for (_, copies) in self.each() {
            copies.read(|state| queue.extend(state.queue().map(|it| it.song.id.clone())));
        }
        queue
    }

    /// What the disk has left, in bytes.
    pub fn free_space(&self) -> u64 {
        // The directory is made with the first song.
        let mut there = self.directory.ancestors();
        let free = there.find_map(|it| copying::free_space(it).ok());
        free.unwrap_or_default()
    }

    /// Those of this listener that are whole.
    pub fn songs(&self, owner: &str) -> Vec<Song> {
        let copies = self.of_owner(owner);
        copies.map_or_else(Vec::new, |copies| {
            copies.read(|state| state.whole().map(|it| it.song.clone()).collect())
        })
    }

    /// The identifiers of all those that are whole, the last asked for first, and in
    /// their order when they were asked for together.
    pub fn ids(&self) -> Vec<String> {
        let mut ids = Vec::new();
        for (_, copies) in self.each() {
            copies.read(|state| {
                ids.extend(state.whole().filter_map(|it| {
                    let (asked, rank) = state.turn(&it.song.id)?;
                    Some((Reverse(asked), rank, it.song.id.clone()))
                }));
            });
        }
        ids.sort();
        ids.into_iter().map(|(.., id)| id).collect()
    }

    /// Changes each time that [`Self::ids`] does.
    pub fn edition(&self) -> u64 {
        let each = self.each().into_iter();
        each.map(|(_, copies)| copies.read(State::edition)).sum()
    }

    /// Those that the server gave, to have them without it.
    pub fn keep_playlists(&self, owner: &str, playlists: Vec<Listing>) {
        let kept_in = self.place_of(owner).playlists();
        if let Some(copies) = self.of_owner(owner) {
            copies.write(move || files::keep(&kept_in, &playlists));
        }
    }

    /// The last that the server gave to this listener.
    pub fn playlists(&self, owner: &str) -> Vec<Listing> {
        let kept = files::read(&self.place_of(owner).playlists());
        let kept = kept.unwrap_or_else(|error| {
            warn!(%error, "the playlists that were kept are not read");
            None
        });
        kept.unwrap_or_default()
    }

    /// Removes those of the listeners who have left. None of these is to be copied yet.
    fn remove_others<'a>(&self, accounts: impl Iterator<Item = &'a Account>) -> io::Result<()> {
        let owners = accounts.map(|it| it.owner());
        let owners = owners.chain([feeds::OWNER.to_owned()]);
        let kept: Vec<_> = owners.map(|it| self.place_of(&it).home()).collect();
        let entries = match fs::read_dir(&self.directory) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
            entries => entries?,
        };
        for entry in entries {
            let path = entry?.path();
            if place::is_of_listener(&path) && !kept.contains(&path) {
                fs::remove_dir_all(path)?;
            }
        }
        Ok(())
    }

    fn place_of(&self, owner: &str) -> Place {
        Place::new(&self.directory, owner)
    }
}

/// How far a whole is, from how far its parts are and how many songs each has.
fn together(parts: &[(Progress, usize)]) -> Option<Progress> {
    let part_of = |progress| match progress {
        Progress::Done => 1.0,
        Progress::Copying(part) => part,
        _ => 0.0,
    };
    let mut unfinished = parts.iter().map(|(it, _)| *it);
    let unfinished = unfinished.find(|it| *it != Progress::Done);
    let is_copying = |(it, _): &(Progress, usize)| matches!(it, Progress::Copying(_));
    if !parts.iter().any(is_copying) {
        return unfinished.or(parts.first().map(|_| Progress::Done));
    }
    let count: usize = parts.iter().map(|(_, count)| count).sum();
    let here = parts.iter().map(|&(it, count)| part_of(it) * count as f64);
    Some(Progress::Copying(here.sum::<f64>() / count as f64))
}

/// These, with those of one server together.
fn by_server<T>(
    all: impl IntoIterator<Item = T>,
    name: impl Fn(&T) -> &str,
) -> BTreeMap<String, Vec<T>> {
    let mut each = BTreeMap::<String, Vec<T>>::new();
    for one in all {
        let owner = scope_of(name(&one)).unwrap_or_default().to_owned();
        each.entry(owner).or_default().push(one);
    }
    each
}

fn lock<T>(shared: &Mutex<T>) -> MutexGuard<'_, T> {
    shared.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Those of one server do not wait for another one. They stay as long as the
/// application runs, with nothing once the listener has left it.
pub struct Downloads {
    copies: Copies,
    each: Mutex<Vec<(String, Arc<downloads::Downloads<Songs>>)>>,
    report: Mutex<Arc<dyn Fn() + Send + Sync>>,
    allows_metered: AtomicBool,
    keys: Keyring,
    feeds: Arc<Feeds>,
    cover_width: u32,
}

/// Those of the application, which may use mobile data as its owner chose. What it
/// keeps is in `state`, the servers too. No cover is wider than `cover_width`, in pixels.
pub fn open(state: &Path, directory: PathBuf, cover_width: u32) -> Arc<Downloads> {
    let keys = Keyring::new(state.join(KEYS));
    let feeds = Arc::new(Feeds::open(state.join(PODCASTS)));
    let downloads = Downloads::new(directory, cover_width, keys, feeds);
    downloads.allow_metered(MobileData::new(state).is_allowed());
    let servers = Servers::<Account>::open(state.join(KEPT));
    let accounts = || servers.all().iter().map(|it| &it.account);
    if servers.are_all() {
        downloads.keep_only(accounts());
    }
    downloads.be(accounts());
    Arc::new(downloads)
}

/// The same for the whole process, which on Android also copies without a window.
#[cfg(target_os = "android")]
pub fn of_process(state: &Path, directory: PathBuf, cover_width: u32) -> Arc<Downloads> {
    static OPENED: Mutex<Option<Arc<Downloads>>> = Mutex::new(None);
    let mut opened = lock(&OPENED);
    Arc::clone(opened.get_or_insert_with(|| open(state, directory, cover_width)))
}

impl Downloads {
    /// Those of nobody yet. No cover is wider than `cover_width`, in pixels.
    pub fn new(directory: PathBuf, cover_width: u32, keys: Keyring, feeds: Arc<Feeds>) -> Self {
        Self {
            copies: Copies {
                directory,
                each: Arc::default(),
            },
            each: Mutex::default(),
            report: Mutex::new(Arc::new(|| {})),
            allows_metered: AtomicBool::new(false),
            keys,
            feeds,
            cover_width,
        }
    }

    /// Removes what was copied for the listeners who have left. Nothing is to be copied
    /// yet.
    pub fn keep_only<'a>(&self, accounts: impl IntoIterator<Item = &'a Account>) {
        if let Err(error) = self.copies.remove_others(accounts.into_iter()) {
            warn!(%error, "copies that nobody hears are left on this device");
        }
    }

    pub fn copies(&self) -> &Copies {
        &self.copies
    }

    /// The podcasts, whose episodes are copied as the songs of a server.
    pub fn feeds(&self) -> &Arc<Feeds> {
        &self.feeds
    }

    /// The keys of the servers, for all those who open them.
    pub fn keys(&self) -> &Keyring {
        &self.keys
    }

    fn each(&self) -> Vec<Arc<downloads::Downloads<Songs>>> {
        let each = lock(&self.each);
        each.iter().map(|(_, songs)| Arc::clone(songs)).collect()
    }

    fn of_owner(&self, owner: &str) -> Option<Arc<downloads::Downloads<Songs>>> {
        let each = lock(&self.each);
        let songs = each.iter().find(|(it, _)| it == owner);
        songs.map(|(_, songs)| Arc::clone(songs))
    }

    /// Tells of the downloads of these listeners, and of those of the podcasts, once they
    /// are read, and goes on with those that are not whole.
    pub fn be<'a>(&self, accounts: impl IntoIterator<Item = &'a Account>) {
        let accounts = accounts.into_iter().map(|it| (it.owner(), Some(it)));
        let all: Vec<_> = accounts.chain([(feeds::OWNER.to_owned(), None)]).collect();
        for (owner, songs) in &*lock(&self.each) {
            if all.iter().all(|(it, _)| it != owner) {
                songs.be(None);
            }
        }
        for (owner, account) in all {
            match self.of_owner(&owner).map_or_else(|| self.start(&owner), Ok) {
                Ok(songs) => songs.be(Some(Listener {
                    account: account.cloned(),
                    place: self.copies.place_of(&owner),
                    server: account
                        .map_or_else(|| self.feeds.server(), |account| account.open(&self.keys)),
                    cover_width: self.cover_width,
                })),
                Err(error) => warn!(%error, "nothing is copied from a server"),
            }
        }
    }

    /// Removes those of a listener who leaves.
    pub fn forget(&self, owner: &str) {
        if let Some(songs) = self.of_owner(owner) {
            songs.be(None);
            let home = self.copies.place_of(owner).home();
            songs
                .copies()
                .write(move || match fs::remove_dir_all(home) {
                    Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
                    removed => removed,
                });
        }
    }

    fn start(&self, owner: &str) -> io::Result<Arc<downloads::Downloads<Songs>>> {
        let report = Arc::clone(&lock(&self.report));
        let songs = Arc::new(downloads::Downloads::new(move || report())?);
        songs.allow_metered(self.allows_metered.load(Ordering::Relaxed));
        songs.follow_network();
        lock(&self.each).push((owner.to_owned(), Arc::clone(&songs)));
        lock(&self.copies.each).push((owner.to_owned(), songs.copies().clone()));
        Ok(songs)
    }

    /// Calls `report`, from another thread, when what is told here has changed.
    pub fn watch(&self, report: impl Fn() + Send + Sync + 'static) {
        let report: Arc<dyn Fn() + Send + Sync> = Arc::new(report);
        *lock(&self.report) = Arc::clone(&report);
        for songs in self.each() {
            let report = Arc::clone(&report);
            songs.watch(move || report());
        }
    }

    pub fn allow_metered(&self, is_allowed: bool) {
        self.allows_metered.store(is_allowed, Ordering::Relaxed);
        for songs in self.each() {
            songs.allow_metered(is_allowed);
        }
    }

    /// The name of an album that is copied, or of the song without one, until all
    /// are whole.
    pub fn underway(&self) -> Option<Underway> {
        let each = self.each().into_iter();
        let each = each.filter_map(|songs| {
            songs.copies().read(|state| {
                state.underway(|it| it.song.album.as_deref().unwrap_or(&it.song.title))
            })
        });
        let mut each: Vec<_> = each.collect();
        let left = each.iter().map(|it| it.left).sum();
        // Another server may keep its own waiting.
        each.sort_by_key(|it| !matches!(it.progress, Progress::Copying(_)));
        let first = each.into_iter().next()?;
        Some(Underway { left, ..first })
    }

    /// Gives up all those that wait to be whole.
    pub fn cancel(&self) {
        for songs in self.each() {
            songs.cancel();
        }
    }

    /// Copies these songs, in this order.
    pub fn add(&self, songs: Vec<Song>) {
        for (owner, songs) in by_server(songs, |song| &song.id) {
            if let Some(of_server) = self.of_owner(&owner) {
                let songs = songs.into_iter();
                of_server.add(songs.map(|song| Copied { song, cover: None }));
            }
        }
    }

    /// Has these songs wait until the listener says otherwise, or go on.
    pub fn pause(&self, songs: HashSet<String>, is_paused: bool) {
        for (owner, songs) in by_server(songs, |song| song) {
            if let Some(of_server) = self.of_owner(&owner) {
                of_server.pause(songs.into_iter().collect(), is_paused);
            }
        }
    }

    /// Copies these songs before the others of their server, in this order.
    pub fn put_first(&self, songs: Vec<String>) {
        for (owner, songs) in by_server(songs, |song| song) {
            if let Some(of_server) = self.of_owner(&owner) {
                of_server.put_first(songs);
            }
        }
    }

    pub fn remove(&self, songs: HashSet<String>) {
        for (owner, songs) in by_server(songs, |song| song) {
            if let Some(of_server) = self.of_owner(&owner) {
                of_server.remove(songs.into_iter().collect());
            }
        }
    }

    /// The server of this listener is back.
    pub fn resume(&self, owner: &str) {
        if let Some(songs) = self.of_owner(owner) {
            songs.resume();
        }
    }
}
