//! The threads that read what the listener has, on the drives and on their servers.

use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;
use std::{io, mem, thread};

use bathynomos_audio_core::directory::Suggestion;
use bathynomos_audio_core::downloads::Copies;
use bathynomos_audio_core::library::{Kind, Song};
use bathynomos_audio_core::listing::Listing;
use bathynomos_audio_core::server::account::Account;
use bathynomos_audio_core::server::feeds::{self, Feeds};
use bathynomos_audio_core::server::keys::Keyring;
use bathynomos_audio_core::server::scoped::outside;
use bathynomos_audio_core::server::{Server, Trouble};
use bathynomos_kit::covers::Covers;
use bathynomos_kit::mounts::Mounts;
use bathynomos_kit::servers::Account as _;
use bathynomos_kit::worker::Worker;
use tracing::{error, warn};
use uuid::Uuid;

use crate::records::{Followed, Records, Shelf};
use crate::track::{Source, Track};

/// How often the podcasts are read again.
const PODCASTS_EVERY: Duration = Duration::from_secs(60 * 60);
/// The same when some did not answer.
const PODCASTS_AGAIN: Duration = Duration::from_secs(5 * 60);

/// What the device keeps of the servers.
pub struct Kept {
    pub copies: Copies,
    pub keys: Keyring,
    pub feeds: Arc<Feeds>,
    /// `None` where no cover can be kept.
    pub covers: Option<Arc<Covers>>,
}

/// Where the music is, beside the servers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Place {
    Directories(Vec<PathBuf>),
    /// Those that are plugged in, as they come and go.
    Drives,
}

/// What the threads tell.
pub enum Told {
    /// All that the listener has now.
    Records {
        records: Box<Records>,
        /// A server is still to give its music.
        awaits_server: bool,
    },
    /// Whether there are drives, which may be closed to the application. Before what
    /// is on them.
    Drives { are_plugged: bool },
    /// Why the server of this owner does not give its music; `None` once it does.
    Server(String, Option<Trouble>),
}

type Tell = Arc<dyn Fn(Told) + Send + Sync>;

/// What each place has, as far as it is read.
#[derive(Default)]
struct Shelves {
    drives: Option<Shelf>,
    /// In the order in which they were linked.
    servers: Vec<Served>,
    followed: Followed,
    /// The songs of the drives that the listener put in their list.
    list: Vec<String>,
    /// The songs that are played from another server, with what it calls them.
    twins: Vec<(String, String)>,
}

/// A server that is read.
struct Served {
    /// Of its account.
    owner: String,
    /// No other has it: a listener who signs in again has a new one.
    turn: u64,
    shelf: Shelf,
    /// What makes tracks of its songs, once it is open.
    source: Option<Source>,
    /// What the listener put in their list, or took out, since it was read. The last
    /// comes last.
    listed: Vec<(String, bool)>,
    is_awaited: bool,
}

impl Served {
    /// The songs that were copied, and that the server does not give. Those that were
    /// there stay the same.
    fn kept(&self, copies: &Copies) -> Vec<Track> {
        let Some(source) = &self.source else {
            return Vec::new();
        };
        kept(
            copies,
            &self.owner,
            source,
            &self.shelf.tracks,
            &self.shelf.kept,
        )
    }

    /// Remembers them, to have them without the server.
    fn keep_playlists(&self, copies: &Copies) {
        copies.keep_playlists(&self.owner, self.shelf.playlists.clone());
    }
}

/// The songs that were copied from the server of this owner, and that are not among those
/// that it gives. Those that were there stay the same.
fn kept(
    copies: &Copies,
    owner: &str,
    source: &Source,
    given: &[Track],
    before: &[Track],
) -> Vec<Track> {
    let given: HashSet<_> = given.iter().map(|it| &*it.song().id).collect();
    let songs = copies.songs(owner).into_iter();
    let songs = songs.filter(|song| !given.contains(&*song.id));
    let kept = songs.map(|song| {
        let same = before.iter().find(|it| it.song().id == song.id).cloned();
        same.unwrap_or_else(|| Track::new(song, source.clone()))
    });
    kept.collect()
}

/// The threads end with the application.
pub struct Sources {
    shared: Shared,
    /// Follows what the listener changes, in order.
    worker: Worker,
}

impl Sources {
    /// A server that does not answer is asked again after `retry_after`. `list` has the
    /// songs of the drives that the listener put in their list.
    pub fn open(
        place: Place,
        servers: Vec<ToRead>,
        list: Vec<String>,
        kept: Kept,
        retry_after: Duration,
        tell: Tell,
    ) -> io::Result<Self> {
        let shared = Shared {
            shelves: Arc::new(Mutex::new(Shelves {
                list,
                ..Shelves::default()
            })),
            turns: Arc::default(),
            copies: kept.copies,
            keys: kept.keys,
            feeds: kept.feeds,
            covers: kept.covers,
            retry_after,
            tell,
        };
        for server in servers {
            shared.read(server);
        }
        look_in(place, shared.clone())?;
        let podcasts = shared.clone();
        let following = thread::Builder::new().name("podcasts".to_owned());
        following.spawn(move || follow_podcasts(&podcasts))?;
        Ok(Self {
            shared,
            worker: Worker::new("records")?,
        })
    }

    /// Reads a server, or reads it again.
    pub fn read(&self, server: ToRead) {
        let shared = self.shared.clone();
        self.worker.run(move || shared.read(server));
    }

    /// Shows nothing more of the server of this owner.
    pub fn leave(&self, owner: String) {
        let shared = self.shared.clone();
        self.worker.run(move || {
            shared.change(|shelves| shelves.servers.retain(|it| it.owner != owner));
        });
    }

    /// Shows songs of the server of this owner in the list of the listener, or not any
    /// more.
    pub fn put_in_list(&self, owner: String, songs: Vec<String>, is_in: bool) {
        let shared = self.shared.clone();
        self.worker
            .run(move || shared.put_in_list(&owner, songs, is_in));
    }

    /// Shows the songs that were copied since, or not those that were removed.
    pub fn follow_copies(&self) {
        let shared = self.shared.clone();
        self.worker.run(move || shared.follow_copies());
    }

    /// Shows the podcasts as they now are.
    pub fn show_podcasts(&self) {
        let shared = self.shared.clone();
        self.worker.run(move || shared.show_podcasts());
    }

    /// Has the cover of a podcast that the listener could follow.
    pub fn face_of(&self, suggestion: &Suggestion) -> Track {
        let face = Song {
            title: suggestion.title.clone(),
            kind: Kind::Episode,
            cover: suggestion
                .cover
                .as_deref()
                .map(|it| outside(feeds::OWNER, it)),
            ..Song::default()
        };
        // Not kept with those that the listener follows.
        let server = self.shared.feeds.server();
        Track::new(face, Source::Server(server, Copies::default(), None))
    }

    /// Shows these songs of the drives in the list of the listener, in place of those
    /// that were there.
    pub fn show_list(&self, list: Vec<String>) {
        let shared = self.shared.clone();
        self.worker
            .run(move || shared.change(|shelves| shelves.list = list));
    }
}

/// A server to read.
pub struct ToRead {
    pub account: Account,
    /// Songs that it is still to be told are in the list of the listener, or not any
    /// more.
    pub listed: Vec<(String, bool)>,
}

#[derive(Clone)]
struct Shared {
    shelves: Arc<Mutex<Shelves>>,
    /// Counts those that were given.
    turns: Arc<AtomicU64>,
    copies: Copies,
    keys: Keyring,
    feeds: Arc<Feeds>,
    covers: Option<Arc<Covers>>,
    retry_after: Duration,
    tell: Tell,
}

impl Shared {
    fn read(&self, server: ToRead) {
        let owner = server.account.owner();
        let turn = self.turns.fetch_add(1, Ordering::Relaxed);
        let served = Served {
            owner: owner.clone(),
            turn,
            shelf: Shelf::default(),
            source: None,
            listed: server.listed,
            is_awaited: true,
        };
        self.change(|shelves| {
            let mut servers = shelves.servers.iter_mut();
            match servers.find(|it| it.owner == owner) {
                Some(before) => *before = served,
                None => shelves.servers.push(served),
            }
        });
        let shared = self.clone();
        // Another may be stuck on a server that does not answer.
        let reading = thread::Builder::new().name("server".to_owned());
        if let Err(error) = reading.spawn(move || follow_server(&shared, turn, &server.account)) {
            error!(%error, "a server is not read");
        }
    }

    /// Tells of all that there is, after this change.
    fn change(&self, change: impl FnOnce(&mut Shelves)) {
        self.change_if(|shelves| {
            change(shelves);
            true
        });
    }

    /// The same, if it says that it changed something.
    fn change_if(&self, change: impl FnOnce(&mut Shelves) -> bool) {
        let mut shelves = self.lock();
        if change(&mut shelves) {
            self.tell_of(&mut shelves);
        }
    }

    /// The same, about what a server gives, unless the listener left it or signed in
    /// again.
    fn change_server(&self, turn: u64, change: impl FnOnce(&mut Served) -> bool) {
        self.change_if(|shelves| {
            let mut servers = shelves.servers.iter_mut();
            servers.find(|it| it.turn == turn).is_some_and(change)
        });
    }

    /// Shows what was kept of the server, until it answers.
    fn put_source(&self, turn: u64, source: Source, mut playlists: Vec<Listing>) {
        self.change_server(turn, |served| {
            put_all_in_list(&mut playlists, &served.listed);
            served.shelf.playlists = playlists;
            served.source = Some(source);
            served.shelf.kept = served.kept(&self.copies);
            true
        });
    }

    fn podcasts(&self) -> Source {
        let covers = self.covers.as_ref().map(|it| it.of(feeds::OWNER));
        Source::Server(self.feeds.server(), self.copies.clone(), covers)
    }

    fn show_podcasts(&self) {
        let source = self.podcasts();
        self.change(|shelves| {
            let songs = self.feeds.server().songs().unwrap_or_default().into_iter();
            let episodes: Vec<_> = songs.map(|song| Track::new(song, source.clone())).collect();
            shelves.followed = Followed {
                shows: self.feeds.shows(),
                kept: kept(
                    &self.copies,
                    feeds::OWNER,
                    &source,
                    &episodes,
                    &shelves.followed.kept,
                ),
                episodes,
                source: Some(source),
            };
        });
    }

    fn put_songs(&self, turn: u64, shelf: Shelf) {
        self.change_server(turn, |served| {
            (self.tell)(Told::Server(served.owner.clone(), None));
            let before = mem::replace(&mut served.shelf, shelf);
            served.shelf.playlists = before.playlists;
            served.shelf.kept = served.kept(&self.copies);
            served.is_awaited = false;
            true
        });
    }

    /// They come after the songs, which the listener waits for.
    fn put_playlists(&self, turn: u64, mut playlists: Vec<Listing>) {
        self.change_server(turn, |served| {
            put_all_in_list(&mut playlists, &served.listed);
            let is_new = served.shelf.playlists != playlists;
            if is_new {
                served.shelf.playlists = playlists;
                served.keep_playlists(&self.copies);
            }
            is_new
        });
    }

    fn follow_copies(&self) {
        self.change_if(|shelves| {
            let is_copied = |song: &str| self.copies.of(song).is_some();
            let mut twins = shelves.twins.iter();
            // It is to be played from where it was copied.
            let mut is_new = twins.any(|(song, twin)| is_copied(song) && !is_copied(twin));
            for served in &mut shelves.servers {
                let kept = served.kept(&self.copies);
                is_new |= served.shelf.kept != kept;
                served.shelf.kept = kept;
            }
            let followed = &mut shelves.followed;
            if let Some(source) = &followed.source {
                let (episodes, before) = (&followed.episodes, &followed.kept);
                let kept = kept(&self.copies, feeds::OWNER, source, episodes, before);
                is_new |= followed.kept != kept;
                followed.kept = kept;
            }
            is_new
        });
    }

    fn put_in_list(&self, owner: &str, songs: Vec<String>, is_in: bool) {
        self.change(|shelves| {
            let mut servers = shelves.servers.iter_mut();
            let Some(served) = servers.find(|it| it.owner == owner) else {
                return;
            };
            for song in songs {
                Listing::put_in_list(&mut served.shelf.playlists, &song, is_in);
                served.listed.retain(|(it, _)| *it != song);
                served.listed.push((song, is_in));
            }
            served.keep_playlists(&self.copies);
        });
    }

    /// The server does not give anything for now.
    fn give_up(&self, turn: u64, trouble: Trouble) {
        self.change_server(turn, |served| {
            (self.tell)(Told::Server(served.owner.clone(), Some(trouble)));
            mem::take(&mut served.is_awaited)
        });
    }

    fn is_current(&self, turn: u64) -> bool {
        self.lock().servers.iter().any(|it| it.turn == turn)
    }

    fn lock(&self) -> MutexGuard<'_, Shelves> {
        self.shelves.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Under the lock, so that what is told last is what there is.
    fn tell_of(&self, shelves: &mut Shelves) {
        // A server may answer before the drives are read, which takes less time.
        if let Some(drives) = &shelves.drives {
            let servers: Vec<_> = shelves.servers.iter().map(|it| &it.shelf).collect();
            let records = Records::join(drives, &servers, &shelves.followed, &shelves.list);
            shelves.twins = records.twins_on_servers();
            (self.tell)(Told::Records {
                records: Box::new(records),
                awaits_server: shelves.servers.iter().any(|it| it.is_awaited),
            });
        }
    }

    fn put_drives(&self, directories: &[PathBuf]) {
        let drives = Shelf::of_directories(directories);
        self.change(|shelves| shelves.drives = Some(drives));
    }
}

fn put_all_in_list(playlists: &mut Vec<Listing>, listed: &[(String, bool)]) {
    for (song, is_in) in listed {
        Listing::put_in_list(playlists, song, *is_in);
    }
}

/// Reads what is there, and again each time that a drive comes or goes.
fn look_in(place: Place, shared: Shared) -> io::Result<()> {
    let library = thread::Builder::new().name("library".to_owned());
    match place {
        Place::Directories(directories) => library.spawn(move || {
            shared.show_podcasts();
            shared.put_drives(&directories);
        })?,
        Place::Drives => {
            let mut mounts = Mounts::open()?;
            library.spawn(move || {
                shared.show_podcasts();
                loop {
                    let drives = mounts.drives();
                    (shared.tell)(Told::Drives {
                        are_plugged: !drives.is_empty(),
                    });
                    shared.put_drives(&drives);
                    if let Err(error) = mounts.wait() {
                        error!(%error, "the drives are not followed any more");
                        return;
                    }
                }
            })?
        }
    };
    Ok(())
}

/// Reads the podcasts again, from time to time.
fn follow_podcasts(shared: &Shared) {
    let renew = |podcasts: &[Uuid]| {
        let renewal = shared.feeds.renew(podcasts);
        if renewal.is_new {
            shared.show_podcasts();
        }
        renewal.absent
    };
    loop {
        let mut absent = renew(&shared.feeds.ids());
        let (mut left, mut pause) = (PODCASTS_EVERY, PODCASTS_AGAIN);
        while !absent.is_empty() && pause < left {
            thread::sleep(pause);
            absent = renew(&absent);
            left -= pause;
            pause *= 2;
        }
        thread::sleep(left);
    }
}

/// Reads the server, until it gives its music or the listener leaves it.
fn follow_server(shared: &Shared, turn: u64, account: &Account) {
    let owner = account.owner();
    let server = account.open(&shared.keys);
    let covers = shared.covers.as_ref().map(|covers| covers.of(&owner));
    let source = Source::Server(Arc::clone(&server), shared.copies.clone(), covers);
    shared.put_source(turn, source.clone(), shared.copies.playlists(&owner));
    while shared.is_current(turn) {
        let error = match Shelf::of_server(&*server, &source) {
            Ok(shelf) => {
                shared.put_songs(turn, shelf);
                return follow_playlists(shared, turn, &*server);
            }
            Err(error) => error,
        };
        warn!(%error, "the server does not give its music");
        let trouble = Trouble::from(&error);
        shared.give_up(turn, trouble);
        // To insist would look like an attack.
        if trouble.is_of_account() {
            return;
        }
        thread::sleep(shared.retry_after);
    }
}

/// Reads them until the server gives them. Its songs can be played meanwhile.
fn follow_playlists(shared: &Shared, turn: u64, server: &dyn Server) {
    while shared.is_current(turn) {
        match Listing::all_of_server(server, || shared.is_current(turn)) {
            Ok(playlists) => return shared.put_playlists(turn, playlists),
            Err(error) => warn!(%error, "the server does not give its playlists"),
        }
        thread::sleep(shared.retry_after);
    }
}
