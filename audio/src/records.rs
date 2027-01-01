//! All that the listener has, ready to be shown and played.

use std::cmp::Reverse;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::hash::Hash;
use std::io;
use std::iter;
use std::mem;
use std::path::PathBuf;

use bathynomos_audio_core::library::{
    ALBUMS_PER_ROW, Album, Artist, Clue, Genre, Kind, Library, Song, sort_key,
};
use bathynomos_audio_core::listing::Listing;
use bathynomos_audio_core::server::feeds::Show;
use bathynomos_audio_core::server::{self, Row, Server, unless_absent};
use tracing::warn;

use crate::drive::{self, Found};
use crate::names::Names;
use crate::track::{Source, Track};

/// What one place has: the drives, or a server.
#[derive(Default)]
pub struct Shelf {
    pub tracks: Vec<Track>,
    /// Those that were copied from the server, and that it does not give.
    pub kept: Vec<Track>,
    /// Lead to the albums that came last, and to those played last elsewhere.
    pub added: Vec<Clue>,
    pub played: Vec<Clue>,
    pub playlists: Vec<Listing>,
}

/// The podcasts that the listener follows, and their episodes.
#[derive(Default)]
pub struct Followed {
    pub shows: Vec<Show>,
    pub episodes: Vec<Track>,
    /// Those that were copied, and that the feeds do not have any more.
    pub kept: Vec<Track>,
    /// What makes tracks of the names of the podcasts.
    pub source: Option<Source>,
}

/// A podcast, with its episodes that are here.
pub struct Podcast {
    pub show: Show,
    /// Has its cover.
    pub face: Option<Track>,
    /// Their places among [`Records::readings`], the latest first.
    pub episodes: Vec<usize>,
}

impl Shelf {
    /// Reads all the songs of these directories.
    pub fn of_directories(directories: &[PathBuf]) -> Self {
        let found = directories.iter().flat_map(|root| drive::find(root));
        let mut read: Vec<_> = found
            .filter_map(|found| Some((song(&found)?, found)))
            .collect();
        read.sort_by_key(|(_, found)| Reverse(found.written));
        let added = read.iter().map(|(song, _)| Clue::Song(song.id.clone()));
        Self {
            added: added.collect(),
            tracks: read
                .into_iter()
                .map(|(song, found)| Track::new(song, Source::Drive(found)))
                .collect(),
            ..Self::default()
        }
    }

    /// `source` is the server, as its tracks have it.
    pub fn of_server(server: &dyn Server, source: &Source) -> server::Result<Self> {
        let songs = server.songs()?.into_iter();
        Ok(Self {
            added: unless_absent(server.row(Row::AddedLately))?,
            played: unless_absent(server.row(Row::PlayedLately))?,
            tracks: songs.map(|song| Track::new(song, source.clone())).collect(),
            ..Self::default()
        })
    }
}

/// A [`Listing`], with what is here of it.
pub struct Playlist {
    id: Option<String>,
    pub title: Option<String>,
    /// One at least, in the order of the listener. The same can come twice.
    pub tracks: Vec<Track>,
    /// Those that have the covers of its first albums, four at most.
    pub faces: Vec<Track>,
}

/// What a card of the home shows, by its place in the records.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Card {
    Album(usize),
    /// This one and the next are among [`Records::readings`].
    Book(usize),
    Episode(usize),
    Podcast(usize),
    Artist(usize),
    /// Leads to those that the listener could follow.
    FindPodcast,
}

#[derive(Default)]
pub struct Records {
    library: Library,
    /// The books, then the episodes, each as an album of its files.
    readings: Library,
    /// How many of those are books.
    books: usize,
    podcasts: Vec<Podcast>,
    artists: Vec<Artist>,
    genres: Vec<Genre>,
    names: Names,
    /// The album of each song and the book of each file, by their identifiers.
    places: HashMap<String, Card>,
    /// All the songs, sorted by title.
    songs: Vec<String>,
    /// By the identifiers of their songs.
    tracks: HashMap<String, Track>,
    /// What came last.
    added: Vec<Card>,
    /// Those that were played last elsewhere.
    played: Vec<usize>,
    playlists: Vec<Playlist>,
    /// The songs that are played from elsewhere, by what a server calls them.
    twins: HashMap<String, String>,
    /// Those of them that were played on their server, with the one that is played here.
    twins_heard: Vec<(String, Track)>,
}

/// As many as a square of them shows.
const FACES: usize = 4;

impl Records {
    /// What the drives and the servers have, together. A song that several have is
    /// played from a drive, or else from the server that it was copied from, or from the
    /// first one. `list` has the songs of the drives that the listener put in their list.
    pub fn join(drives: &Shelf, servers: &[&Shelf], followed: &Followed, list: &[String]) -> Self {
        let mut tracks = drives.tracks.clone();
        let mut twins = Twins::default();
        for server in servers {
            let theirs = || server.tracks.iter().chain(&server.kept);
            let found = twins_in(&tracks, theirs());
            let alone = theirs().filter(|track| !found.songs.contains_key(&track.song().id));
            tracks.extend(alone.cloned());
            twins.songs.extend(found.songs);
            twins.shelves.extend(found.shelves);
        }
        twins.prefer_copied(&mut tracks, servers);
        tracks.extend(followed.episodes.iter().chain(&followed.kept).cloned());
        let mut records = Self::new(tracks, &[]);
        records.follow(followed);
        let shelves = || iter::once(drives).chain(servers.iter().copied());
        let clues = |clues: &[Clue]| clues.iter().map(|clue| twins.of(clue)).collect::<Vec<_>>();
        let added = shelves().map(|it| records.cards_of(clues(&it.added).into_iter()));
        let added = in_turn(&added.collect::<Vec<_>>());
        let played = shelves().map(|it| records.library.row(&clues(&it.played)));
        records.played = in_turn(&played.collect::<Vec<_>>());
        records.added = added;
        let here = |song| {
            let song = twins.songs.get(song).unwrap_or(song);
            records.tracks.get(song).cloned()
        };
        let playlist = |id: Option<&String>, title: Option<&String>, tracks: Vec<_>| Playlist {
            id: id.cloned(),
            title: title.cloned(),
            faces: records.faces_of(&tracks),
            tracks,
        };
        let (listed, others): (Vec<_>, Vec<_>) = servers
            .iter()
            .flat_map(|it| &it.playlists)
            .partition(|it| it.title.is_none());
        let mut listed: Vec<_> = list
            .iter()
            .chain(listed.iter().flat_map(|it| &it.songs))
            .filter_map(here)
            .collect();
        let mut known = HashSet::new();
        listed.retain(|track| known.insert(track.song().id.clone()));
        let others = others.into_iter().map(|listing| {
            let tracks = listing.songs.iter().filter_map(here);
            playlist(
                listing.id.as_ref(),
                listing.title.as_ref(),
                tracks.collect(),
            )
        });
        let playlists = iter::once(playlist(None, None, listed)).chain(others);
        records.playlists = playlists.filter(|it| !it.tracks.is_empty()).collect();
        for (song, twin) in &twins.songs {
            if let Some(&place) = records.places.get(twin) {
                records.places.insert(song.clone(), place);
            }
        }
        let theirs = servers
            .iter()
            .flat_map(|it| it.tracks.iter().chain(&it.kept));
        let heard = theirs.filter(|track| track.song().played.is_some());
        let heard = heard.filter_map(|track| {
            let played = twins.songs.get(&track.song().id)?;
            Some((played.clone(), track.clone()))
        });
        records.twins_heard = heard.collect();
        records.twins = twins.songs;
        records
    }

    /// The clues lead to what came last.
    pub fn new(mut tracks: Vec<Track>, added: &[Clue]) -> Self {
        // Two drives can hold the same songs.
        let mut known = HashSet::new();
        tracks.retain(|track| known.insert(track.song().id.clone()));
        let of = |kind| {
            let songs = tracks.iter().map(Track::song);
            Library::new(songs.filter(|song| song.kind == kind).cloned())
        };
        let (library, mut readings) = (of(Kind::Music), of(Kind::Book));
        let books = readings.albums.len();
        let songs = tracks.iter().map(Track::song);
        let episodes = songs.filter(|song| song.kind == Kind::Episode);
        readings.albums.extend(episodes.map(episode));
        let albums = library.albums.iter().enumerate();
        let albums = albums.map(|(place, album)| (Card::Album(place), album));
        let read = readings.albums.iter().enumerate();
        let read = read.map(|(place, album)| (reading(place, books), album));
        let places = albums.chain(read).flat_map(|(card, album)| {
            let songs = album.songs.iter();
            songs.map(move |song| (song.id.clone(), card))
        });
        let artists = library.artists();
        let names = {
            let (books, episodes) = readings.albums.split_at(books);
            Names::of(&library, &artists, books, episodes)
        };
        let mut songs: Vec<_> = library.songs().collect();
        songs.sort_by_cached_key(|song| {
            let artist = song.artist.as_deref().map(sort_key);
            (sort_key(&song.title), artist)
        });
        let songs = songs.into_iter().map(|song| song.id.clone()).collect();
        let mut records = Self {
            songs,
            names,
            artists,
            genres: library.genres(),
            places: places.collect(),
            added: Vec::new(),
            played: Vec::new(),
            playlists: Vec::new(),
            twins: HashMap::new(),
            twins_heard: Vec::new(),
            tracks: tracks
                .into_iter()
                .map(|track| (track.song().id.clone(), track))
                .collect(),
            library,
            readings,
            books,
            podcasts: Vec::new(),
        };
        records.added = records.cards_of(added.iter().cloned());
        records
    }

    /// What these clues lead to, each once and in the same order.
    fn cards_of(&self, clues: impl Iterator<Item = Clue>) -> Vec<Card> {
        let (albums, books) = (self.library.places(), self.readings.places());
        each_once(clues.filter_map(|clue| {
            let album = albums.get(&clue).map(|&it| Card::Album(it));
            album.or_else(|| books.get(&clue).map(|&it| self.card_of_reading(it)))
        }))
    }

    /// Finds the episodes of these podcasts.
    fn follow(&mut self, followed: &Followed) {
        let mut episodes = HashMap::<&str, Vec<usize>>::new();
        for (place, album) in self.readings.albums.iter().enumerate().skip(self.books) {
            if let Some(song) = album.songs.first() {
                episodes.entry(&*song.shelf).or_default().push(place);
            }
        }
        let podcasts = followed.shows.iter().map(|show| {
            let mut episodes = episodes.remove(&*show.shelf).unwrap_or_default();
            // Those of the same time stay as the feed has them.
            episodes.sort_by_key(|&place| Reverse(self.readings.albums[place].songs[0].published));
            let face = Song {
                id: show.shelf.clone(),
                title: show.title.clone(),
                kind: Kind::Episode,
                cover: show.cover.clone(),
                ..Song::default()
            };
            Podcast {
                show: show.clone(),
                face: followed.source.clone().map(|it| Track::new(face, it)),
                episodes,
            }
        });
        self.podcasts = podcasts.collect();
        let shows = followed.shows.iter();
        let names = shows.map(|show| (&*show.title, show.author.as_deref()));
        self.names.learn_podcasts(names);
    }

    /// The card of what is at this place among the readings.
    pub fn card_of_reading(&self, place: usize) -> Card {
        reading(place, self.books)
    }

    /// What is read to the listener, each as an album of its files.
    pub fn books(&self) -> &[Album] {
        &self.readings.albums[..self.books]
    }

    /// All that goes on from where the listener stopped: the books, then the episodes.
    pub fn readings(&self) -> &[Album] {
        &self.readings.albums
    }

    /// The place of the reading of a file.
    pub fn reading_of(&self, file: &str) -> Option<usize> {
        match self.places.get(file)? {
            Card::Book(place) | Card::Episode(place) => Some(*place),
            _ => None,
        }
    }

    /// By their titles.
    pub fn podcasts(&self) -> &[Podcast] {
        &self.podcasts
    }

    /// The podcast of the episode at this place among the readings.
    pub fn podcast_of(&self, reading: usize) -> Option<usize> {
        let shelf = &self.readings().get(reading)?.songs.first()?.shelf;
        self.podcasts.iter().position(|it| it.show.shelf == *shelf)
    }

    pub fn albums(&self) -> &[Album] {
        &self.library.albums
    }

    /// All the songs, sorted by title.
    pub fn songs(&self) -> &[String] {
        &self.songs
    }

    pub fn artists(&self) -> &[Artist] {
        &self.artists
    }

    pub fn genres(&self) -> &[Genre] {
        &self.genres
    }

    /// Those that have the covers of its first albums, as of a [`Playlist`].
    pub fn faces_of_genre(&self, genre: &Genre) -> Vec<Track> {
        let albums = genre.albums.iter().take(FACES);
        let faces = albums.filter_map(|&album| self.face_of(self.albums().get(album)?));
        faces.cloned().collect()
    }

    pub fn playlists(&self) -> &[Playlist] {
        &self.playlists
    }

    pub fn added(&self) -> &[Card] {
        &self.added
    }

    /// The places of the albums of these songs, then those of the albums that were
    /// played elsewhere, each once.
    pub fn played(&self, songs: &[String]) -> Vec<usize> {
        let here = songs.iter().filter_map(|song| self.album_of(song));
        each_once(here.chain(self.played.iter().copied()))
    }

    /// The places of the artists of these cards, each once.
    pub fn artists_of(&self, cards: &[Card]) -> Vec<usize> {
        let artist = |card: &Card| match *card {
            Card::Album(album) => self.artist_of(album),
            Card::Artist(artist) => Some(artist),
            _ => None,
        };
        each_once(cards.iter().filter_map(artist))
    }

    /// The albums and the books of these songs, each once.
    pub fn cards_with(&self, songs: &[String]) -> Vec<Card> {
        each_once(
            songs
                .iter()
                .filter_map(|song| self.places.get(song).copied()),
        )
    }

    /// The place of the album of a song.
    pub fn album_of(&self, song: &str) -> Option<usize> {
        match self.places.get(song)? {
            Card::Album(place) => Some(*place),
            _ => None,
        }
    }

    pub fn names(&self) -> &Names {
        &self.names
    }

    /// What the same song is called here: a drive that has it too may have come, or
    /// left.
    pub fn song_as_in<'a>(&'a self, before: &'a Self, song: &'a str) -> Option<&'a str> {
        let is_here = |song: &&str| self.tracks.contains_key(*song);
        let elsewhere = self.twins.get(song).map(String::as_str);
        let on_server = || {
            let twins = before.twins.iter().filter(|(_, twin)| *twin == song);
            let mut twins = twins.map(|(server, _)| server.as_str());
            twins.find(is_here)
        };
        Some(song).filter(is_here).or(elsewhere).or_else(on_server)
    }

    /// The place of what was at another one before the songs were read again. An
    /// album is known by any of its songs: the others may be gone.
    pub fn album_as_in(&self, before: &Self, place: usize) -> Option<usize> {
        let mut songs = before.albums().get(place)?.songs.iter();
        songs.find_map(|song| self.album_of(self.song_as_in(before, &song.id)?))
    }

    pub fn reading_as_in(&self, before: &Self, place: usize) -> Option<usize> {
        let mut files = before.readings().get(place)?.songs.iter();
        files.find_map(|file| self.reading_of(self.song_as_in(before, &file.id)?))
    }

    pub fn podcast_as_in(&self, before: &Self, place: usize) -> Option<usize> {
        let shelf = &before.podcasts.get(place)?.show.shelf;
        self.podcasts.iter().position(|it| it.show.shelf == *shelf)
    }

    pub fn artist_as_in(&self, before: &Self, place: usize) -> Option<usize> {
        let name = &before.artists.get(place)?.name;
        self.artists.iter().position(|it| it.name == *name)
    }

    pub fn genre_as_in(&self, before: &Self, place: usize) -> Option<usize> {
        let name = sort_key(&before.genres.get(place)?.name);
        let mut genres = self.genres.iter();
        genres.position(|it| sort_key(&it.name) == name)
    }

    pub fn playlist_as_in(&self, before: &Self, place: usize) -> Option<usize> {
        let id = &before.playlists.get(place)?.id;
        self.playlists.iter().position(|it| it.id == *id)
    }

    /// All the music, album after album.
    pub fn all(&self) -> Vec<Track> {
        let songs = self.library.songs();
        songs.filter_map(|song| self.track(song)).cloned().collect()
    }

    /// All that has a cover.
    pub fn tracks(&self) -> impl Iterator<Item = &Track> {
        let faces = self.podcasts.iter().filter_map(|it| it.face.as_ref());
        self.tracks.values().chain(faces)
    }

    /// The song that has this identifier.
    pub fn find(&self, song: &str) -> Option<&Track> {
        self.tracks.get(song)
    }

    /// The same, also by what a server calls a song that is played from elsewhere.
    pub fn find_twin(&self, song: &str) -> Option<&Track> {
        self.find(self.twins.get(song).map_or(song, String::as_str))
    }

    /// The songs of the servers that are played from elsewhere and were played there,
    /// with what the one that is played is called.
    pub fn twins_heard(&self) -> &[(String, Track)] {
        &self.twins_heard
    }

    /// Those of an album, in its order.
    pub fn tracks_of(&self, album: &Album) -> Vec<Track> {
        let tracks = album.songs.iter().filter_map(|song| self.track(song));
        tracks.cloned().collect()
    }

    /// What the servers call a song that they have. One can have it twice, on two
    /// copies of an album.
    pub fn on_servers(&self, track: &Track) -> Vec<String> {
        let id = &track.song().id;
        let twins = self.twins.iter().filter(|(_, twin)| *twin == id);
        let mut songs: Vec<_> = twins.map(|(song, _)| song.clone()).collect();
        songs.sort_unstable();
        if track.server().is_some() {
            songs.insert(0, id.clone());
        }
        songs
    }

    /// The songs of a server that are played from another one, with what that one
    /// calls them.
    pub fn twins_on_servers(&self) -> Vec<(String, String)> {
        let is_on_server = |song: &str| self.find(song).is_some_and(|it| it.server().is_some());
        let twins = self.twins.iter().filter(|(_, twin)| is_on_server(twin));
        let twins = twins.map(|(song, twin)| (song.clone(), twin.clone()));
        twins.collect()
    }

    /// Whether the listener put this song in their list.
    pub fn is_in_list(&self, track: &Track) -> bool {
        let mut tracks = self.list().iter();
        tracks.any(|it| it.song().id == track.song().id)
    }

    /// The identifiers of the songs of that list.
    pub fn listed(&self) -> HashSet<&str> {
        self.list().iter().map(|it| &*it.song().id).collect()
    }

    fn list(&self) -> &[Track] {
        let mut lists = self.playlists.iter();
        let list = lists.find(|playlist| playlist.title.is_none());
        list.map_or(&[], |list| &list.tracks)
    }

    /// The one whose page has this album.
    pub fn artist_of(&self, album: usize) -> Option<usize> {
        let mut artists = self.artists.iter();
        artists.position(|artist| artist.albums.contains(&album))
    }

    /// The one that has the cover of an album.
    pub fn face_of(&self, album: &Album) -> Option<&Track> {
        self.tracks.get(&album.id)
    }

    /// The one that has the cover of a song, which is that of its album.
    pub fn face_of_song(&self, song: &Song) -> Option<&Track> {
        let album = match self.places.get(&song.id)? {
            Card::Book(place) | Card::Episode(place) => self.readings().get(*place),
            Card::Album(place) => self.albums().get(*place),
            _ => None,
        };
        self.face_of(album?)
    }

    fn faces_of(&self, tracks: &[Track]) -> Vec<Track> {
        let mut known = HashSet::new();
        let albums = tracks.iter().filter_map(|it| self.album_of(&it.song().id));
        let albums = albums.filter(|&album| known.insert(album)).take(FACES);
        let faces = albums.filter_map(|album| self.face_of(self.albums().get(album)?));
        faces.cloned().collect()
    }

    fn track(&self, song: &Song) -> Option<&Track> {
        self.find(&song.id)
    }
}

/// The card of the reading at this place, when so many are books.
fn reading(place: usize, books: usize) -> Card {
    if place < books {
        Card::Book(place)
    } else {
        Card::Episode(place)
    }
}

/// An episode, as an album of its only file.
fn episode(song: &Song) -> Album {
    Album {
        id: song.id.clone(),
        title: Some(song.title.clone()),
        artist: song.album.clone(),
        has_several_artists: false,
        year: None,
        length: song.length,
        songs: vec![song.clone()],
    }
}

fn each_once<T: Copy + Eq + Hash>(cards: impl Iterator<Item = T>) -> Vec<T> {
    let mut known = HashSet::new();
    cards
        .filter(|&card| known.insert(card))
        .take(ALBUMS_PER_ROW)
        .collect()
}

/// One of each in turn, as long as several have some.
fn in_turn<T: Copy + Eq + Hash>(rows: &[Vec<T>]) -> Vec<T> {
    let longest = rows.iter().map(Vec::len).max().unwrap_or_default();
    each_once(
        (0..longest).flat_map(|place| rows.iter().filter_map(move |row| row.get(place)).copied()),
    )
}

/// The songs of a server that are played from elsewhere.
#[derive(Default)]
struct Twins {
    /// The identifier of the one that is played, by that of the one of the server.
    songs: HashMap<String, String>,
    /// The same, by the shelf of the server.
    shelves: HashMap<String, String>,
}

impl Twins {
    /// Has a song that no drive has played from the server that it was copied from.
    fn prefer_copied(&mut self, tracks: &mut [Track], servers: &[&Shelf]) {
        let mut copied = HashMap::new();
        for track in servers
            .iter()
            .flat_map(|it| it.tracks.iter().chain(&it.kept))
        {
            if let Some(played) = self.songs.get(&track.song().id)
                && track.is_copied()
            {
                copied.entry(played.clone()).or_insert(track);
            }
        }
        let copies = tracks.iter().map(|played| {
            let is_wanting = played.server().is_some() && !played.is_copied();
            let copy = copied.get(&played.song().id);
            copy.filter(|_| is_wanting).copied()
        });
        let copies: Vec<_> = copies.collect();
        let album = |song: &Song| (song.shelf.clone(), song.album.clone());
        let mut shelves = HashMap::<_, HashSet<_>>::new();
        for (played, copy) in tracks.iter().zip(&copies) {
            let shelf = copy.unwrap_or(played).song().shelf.clone();
            let ends = shelves.entry(album(played.song())).or_default();
            ends.insert(shelf);
        }
        // An album without the name of its artist would be split over the shelves.
        let stays_whole = |song: &Song, twin: &Song| {
            let artist = |song: &Song| song.album_artist.as_ref().map(|it| it.to_lowercase());
            let is_same = song.album_artist.is_some() && artist(song) == artist(twin);
            is_same || shelves[&album(song)].len() == 1
        };
        let mut moved = HashMap::new();
        for (played, copy) in tracks.iter_mut().zip(copies) {
            if let Some(track) = copy
                && stays_whole(played.song(), track.song())
            {
                let before = mem::replace(played, track.clone());
                let (before, id) = (before.song(), &track.song().id);
                self.songs.remove(id);
                self.songs.insert(before.id.clone(), id.clone());
                if !before.shelf.is_empty() {
                    self.shelves.insert(before.shelf.clone(), id.clone());
                }
                moved.insert(before.id.clone(), id.clone());
            }
        }
        for played in self.songs.values_mut().chain(self.shelves.values_mut()) {
            if let Some(id) = moved.get(played) {
                played.clone_from(id);
            }
        }
    }

    fn of(&self, clue: &Clue) -> Clue {
        let twin = match clue {
            Clue::Song(song) => self.songs.get(song),
            Clue::Shelf(shelf) => self.shelves.get(shelf),
        };
        twin.map_or_else(|| clue.clone(), |song| Clue::Song(song.clone()))
    }
}

fn twins_in<'a>(elsewhere: &[Track], server: impl Iterator<Item = &'a Track>) -> Twins {
    let library = Library::new(elsewhere.iter().map(|track| track.song().clone()));
    let mut there = HashMap::<_, Vec<_>>::new();
    for (album, songs) in library.albums.iter().map(|album| &album.songs).enumerate() {
        for song in songs {
            if let Some(place) = place_of(song) {
                there.entry(place).or_default().push((album, song));
            }
        }
    }
    let mut albums = HashMap::<_, Vec<_>>::new();
    for song in server.map(Track::song) {
        // The server does not always give an album a shelf.
        let title = song.album.as_deref().map(str::to_lowercase);
        let artist = song.album_artist.as_deref().map(str::to_lowercase);
        let album = (&song.shelf, title, artist);
        albums.entry(album).or_default().push(song);
    }
    let mut twins = Twins::default();
    for ((shelf, ..), songs) in albums {
        let pairs = pairs(&songs, &there);
        // Without the name of its artist, what is left would be another album.
        let is_joined = pairs.len() == songs.len()
            || pairs
                .iter()
                .all(|(song, twin)| song.album_artist.is_some() && twin.album_artist.is_some());
        if let Some((_, first)) = pairs.first()
            && is_joined
        {
            if !shelf.is_empty() {
                twins.shelves.insert(shelf.clone(), first.id.clone());
            }
            let pairs = pairs.iter();
            let pairs = pairs.map(|(song, twin)| (song.id.clone(), twin.id.clone()));
            twins.songs.extend(pairs);
        }
    }
    twins
}

/// Each of these songs of an album with the one that has the same place in the same
/// album elsewhere. None when only another album with the same title is there.
fn pairs<'a>(
    songs: &[&'a Song],
    there: &HashMap<Place, Vec<(usize, &'a Song)>>,
) -> Vec<(&'a Song, &'a Song)> {
    let mut albums = BTreeMap::<_, Vec<_>>::new();
    for &song in songs {
        let place = place_of(song);
        for &(album, twin) in place.iter().filter_map(|it| there.get(it)).flatten() {
            albums.entry(album).or_default().push((song, twin));
        }
    }
    let same = |pairs: &[(&Song, &Song)]| {
        let same = pairs
            .iter()
            .filter(|(song, twin)| song.title.to_lowercase() == twin.title.to_lowercase());
        same.count()
    };
    let nearest = albums.into_values().max_by_key(|pairs| same(pairs));
    // Titles are not always written the same.
    nearest
        .filter(|pairs| 2 * same(pairs) >= pairs.len())
        .unwrap_or_default()
}

/// Its artist, its album, its disc and its number there.
type Place = (String, String, u32, u32);

fn place_of(song: &Song) -> Option<Place> {
    let artist = song.album_artist.as_ref().or(song.artist.as_ref())?;
    let album = song.album.as_ref()?;
    let disc = song.disc.unwrap_or(1);
    Some((
        artist.to_lowercase(),
        album.to_lowercase(),
        disc,
        song.track?,
    ))
}

fn song(found: &Found) -> Option<Song> {
    found
        .read()
        .inspect_err(|error: &io::Error| warn!(%error, "a song is not read"))
        .ok()
        .flatten()
}

#[cfg(test)]
mod tests {
    use std::fs::{self, File};
    use std::sync::Arc;
    use std::time::{Duration, SystemTime};

    use bathynomos_kit::http;
    use jiff::Timestamp;

    use super::*;
    use crate::noting::{Noting, song};
    use crate::plays::Plays;
    use crate::track::test::track;

    #[test]
    fn books_are_apart_from_the_music() {
        let of_album = |id: &str, kind| {
            track(Song {
                id: id.into(),
                kind,
                album: Some("Reef".into()),
                ..Song::default()
            })
        };
        let tracks = vec![
            of_album("song", Kind::Music),
            of_album("one", Kind::Book),
            of_album("two", Kind::Book),
        ];
        let records = Records::new(tracks, &[Clue::Song("one".into())]);
        assert_eq!((records.albums().len(), records.all().len()), (1, 1));
        assert_eq!(records.added(), [Card::Book(0)]);
        assert_eq!(records.books().len(), 1);
        assert_eq!(records.reading_of("two"), Some(0));
        assert_eq!(records.reading_of("song"), None);
        let after = Records::new(vec![of_album("two", Kind::Book)], &[]);
        assert_eq!(after.reading_as_in(&records, 0), Some(0));
    }

    #[test]
    fn what_was_written_last_comes_first() -> io::Result<()> {
        let directory = tempfile::tempdir()?;
        let ago = |hours: u64| SystemTime::now() - Duration::from_secs(3600 * hours);
        for (album, hours) in [("Dawn", 3), ("Dusk", 1), ("Moon", 2)] {
            let album = directory.path().join("Ada").join(album);
            fs::create_dir_all(&album)?;
            let song = File::create(album.join("1 - Song.wav"))?;
            io::copy(&mut &silence()[..], &mut &song)?;
            song.set_modified(ago(hours))?;
        }
        let shelf = Shelf::of_directories(&[directory.path().to_owned()]);
        let records = Records::join(&shelf, &[], &Followed::default(), &[]);
        let titles = records.added().iter().map(|it| match it {
            Card::Album(it) => &records.albums()[*it].title,
            Card::Book(it) => &records.books()[*it].title,
            _ => &None,
        });
        let titles: Vec<_> = titles.flatten().collect();
        assert_eq!(titles, ["Dusk", "Moon", "Dawn"]);
        assert_eq!(records.all().len(), 3);
        Ok(())
    }

    #[test]
    fn a_song_of_two_drives_is_there_once() {
        let drive = || {
            ["a", "b"].map(|id| {
                track(Song {
                    id: id.to_owned(),
                    ..Song::default()
                })
            })
        };
        let records = Records::new([drive(), drive()].concat(), &[]);
        assert_eq!(records.all().len(), 2);
        assert_eq!(records.albums()[0].songs.len(), 2);
    }

    /// An album of Ada, of which the clue leads to the first song.
    fn shelf(source: &str, album: &str, titles: &[&str]) -> Shelf {
        let tracks = titles.iter().zip(1..).map(|(title, number)| {
            track(Song {
                id: format!("{source} {album} {number}"),
                title: (*title).to_owned(),
                album: Some(album.to_owned()),
                album_artist: Some("Ada".to_owned()),
                track: Some(number),
                shelf: format!("{source} {album}"),
                ..Song::default()
            })
        });
        Shelf {
            tracks: tracks.collect(),
            added: vec![Clue::Song(format!("{source} {album} 1"))],
            ..Shelf::default()
        }
    }

    fn songs(records: &Records) -> Vec<Vec<&str>> {
        let albums = records.albums().iter();
        let songs = albums.map(|album| album.songs.iter().map(|song| &*song.id).collect());
        songs.collect()
    }

    #[test]
    fn a_song_that_a_drive_has_too_is_played_from_there() {
        let drives = shelf("drive", "Dawn", &["Low", "High"]);
        let mut server = shelf("server", "Dawn", &["Low", "High (live)", "Slack"]);
        server.played = vec![Clue::Shelf("server Dawn".to_owned())];
        let records = Records::join(&drives, &[&server], &Followed::default(), &[]);
        assert_eq!(
            songs(&records),
            [["drive Dawn 1", "drive Dawn 2", "server Dawn 3"]]
        );
        assert_eq!(records.played(&[]), [0]);
        assert_eq!(records.album_of("server Dawn 1"), Some(0));
    }

    /// Known by its title.
    fn listing(title: Option<&str>, songs: &[&str]) -> Listing {
        Listing {
            id: title.map(str::to_owned),
            title: title.map(str::to_owned),
            songs: songs.iter().map(|song| (*song).to_owned()).collect(),
        }
    }

    #[test]
    fn a_playlist_has_the_songs_that_are_here_in_its_order() {
        let drives = shelf("drive", "Dawn", &["Low"]);
        let mut server = shelf("server", "Dawn", &["Low", "High"]);
        let (low, high) = ("server Dawn 1", "server Dawn 2");
        server.playlists = vec![
            listing(None, &["gone"]),
            listing(Some("Night"), &[high, "gone", low, high]),
        ];
        let records = Records::join(&drives, &[&server], &Followed::default(), &[]);
        let [night] = records.playlists() else {
            panic!("only one has songs");
        };
        assert_eq!(night.title.as_deref(), Some("Night"));
        let songs: Vec<_> = night.tracks.iter().map(|it| &*it.song().id).collect();
        assert_eq!(songs, [high, "drive Dawn 1", high]);
        assert_eq!(night.faces.len(), 1);
    }

    #[test]
    fn a_playlist_that_fails_does_not_hide_the_others() {
        let titles = |failure| {
            let playlists = [("Dawn", None), ("Night", Some(failure)), ("Tide", None)];
            let server = Noting::with_playlists(playlists);
            let read = Listing::all_of_server(&server, || true).ok()?.into_iter();
            Some(read.filter_map(|it| it.title).collect::<Vec<_>>())
        };
        let others = Some(vec!["Dawn".to_owned(), "Tide".to_owned()]);
        assert_eq!(titles(|| http::Error::Missing), others);
        // They are asked for again.
        assert_eq!(titles(|| http::Error::Starting), None);
    }

    #[test]
    fn a_song_is_the_same_when_a_drive_brings_it_or_takes_it_away() {
        let drives = shelf("drive", "Dawn", &["Low"]);
        let server = shelf("server", "Dawn", &["Low", "High"]);
        let without = Records::join(&Shelf::default(), &[&server], &Followed::default(), &[]);
        let with = Records::join(&drives, &[&server], &Followed::default(), &[]);
        let (on_drive, on_server) = ("drive Dawn 1", "server Dawn 1");
        assert_eq!(with.song_as_in(&without, on_server), Some(on_drive));
        assert_eq!(without.song_as_in(&with, on_drive), Some(on_server));
        assert_eq!(with.song_as_in(&with, on_drive), Some(on_drive));
        assert_eq!(without.song_as_in(&with, "gone"), None);
        assert_eq!(without.album_as_in(&with, 0), Some(0));
    }

    #[test]
    fn a_playlist_is_not_taken_for_another_with_its_title() {
        let read = |playlists: &[(&str, &str)]| {
            let mut server = shelf("server", "Dawn", &["Low"]);
            let night = playlists.iter().map(|(id, song)| Listing {
                id: Some((*id).to_owned()),
                ..listing(Some("Night"), &[song])
            });
            let list = listing(None, &["server Dawn 1"]);
            server.playlists = iter::once(list).chain(night).collect();
            Records::join(&Shelf::default(), &[&server], &Followed::default(), &[])
        };
        let here = "server Dawn 1";
        let before = read(&[("1", here), ("2", here), ("3", here)]);
        // Nothing of the first was copied.
        let after = read(&[("1", "gone"), ("3", here), ("2", here)]);
        let places = [0, 1, 2, 3, 4].map(|place| after.playlist_as_in(&before, place));
        assert_eq!(places, [Some(0), None, Some(2), Some(1), None]);
    }

    #[test]
    fn another_album_with_the_same_title_is_not_hidden() {
        let drives = shelf("drive", "Ada", &["Blue", "Navy", "Sky"]);
        let server = shelf("server", "Ada", &["Green", "Lime"]);
        let records = Records::join(&drives, &[&server], &Followed::default(), &[]);
        let counts: Vec<_> = songs(&records).iter().map(Vec::len).collect();
        assert_eq!(counts, [3, 2]);
    }

    #[test]
    fn two_albums_with_the_same_title_each_have_their_twin() {
        let both = |source: &str| {
            let mut blue = shelf(source, "Ada", &["Navy", "Sky"]);
            for (navy, title) in blue.tracks.clone().iter().zip(["Lime", "Moss"]) {
                let song = navy.song().clone();
                blue.tracks.push(track(Song {
                    id: format!("{source} {title}"),
                    title: title.to_owned(),
                    shelf: format!("{source} green"),
                    ..song
                }));
            }
            blue
        };
        let records = Records::join(
            &both("drive"),
            &[&both("server")],
            &Followed::default(),
            &[],
        );
        let songs = records.all();
        assert_eq!(songs.len(), 4);
        assert!(songs.iter().all(|it| it.song().id.starts_with("drive")));
    }

    #[test]
    fn what_was_played_under_the_name_of_a_twin_counts() {
        let at = |second| Timestamp::from_second(second).unwrap_or_default();
        let drives = shelf("drive", "Tides", &["Low", "High"]);
        let mut server = shelf("server", "Tides", &["Low", "High"]);
        let heard = server.tracks[1].song().clone();
        server.tracks[1] = track(Song {
            plays: 5,
            played: Some(at(30)),
            ..heard
        });
        let records = Records::join(&drives, &[&server], &Followed::default(), &[]);
        let mut plays = Plays::default();
        plays.add("drive Tides 1", at(10));
        plays.add("server Tides 1", at(20));
        plays.add("gone", at(20));
        let plays = plays.as_in(&records);
        let told = records.all();
        let told = told.iter().map(Track::song);
        let told: Vec<_> = told.map(|it| (plays.times(it), plays.last(it))).collect();
        assert_eq!(told, [(2, Some(at(20))), (5, Some(at(30)))]);
    }

    #[test]
    fn an_album_in_two_directories_has_one_twin() {
        let mut drives = shelf("drive", "Tides", &["Low", "High"]);
        let last = drives.tracks.pop();
        drives.tracks.extend(last.map(|last| {
            track(Song {
                shelf: "elsewhere".to_owned(),
                ..last.song().clone()
            })
        }));
        let server = shelf("server", "Tides", &["Low", "High"]);
        let records = Records::join(&drives, &[&server], &Followed::default(), &[]);
        assert_eq!(songs(&records), [["drive Tides 1", "drive Tides 2"]]);
    }

    #[test]
    fn albums_that_the_server_does_not_name_are_not_taken_for_one() {
        let loose = |shelf: Shelf| {
            let tracks = shelf.tracks.iter().map(|it| {
                track(Song {
                    shelf: String::new(),
                    ..it.song().clone()
                })
            });
            tracks.collect::<Vec<_>>()
        };
        let mut drives = shelf("drive", "Dawn", &["Low", "High", "Slack"]);
        drives
            .tracks
            .extend(shelf("drive", "Dusk", &["Ebb"]).tracks);
        let mut server = Shelf::default();
        server
            .tracks
            .extend(loose(shelf("server", "Dawn", &["Low", "High", "Slack"])));
        server
            .tracks
            .extend(loose(shelf("server", "Dusk", &["Flow"])));
        let records = Records::join(&drives, &[&server], &Followed::default(), &[]);
        assert!(records.all().iter().any(|it| it.song().title == "Flow"));
        assert_eq!(records.all().len(), 5);
    }

    #[test]
    fn what_came_last_on_the_drives_and_on_the_server_takes_turns() {
        let join = |shelves: [Shelf; 2]| {
            let [mut one, other] = shelves;
            one.tracks.extend(other.tracks);
            one.added.extend(other.added);
            one
        };
        let drives = join(["C", "A"].map(|album| shelf("drive", album, &["Low"])));
        let server = join(["D", "B"].map(|album| shelf("server", album, &["Low"])));
        let records = Records::join(&drives, &[&server], &Followed::default(), &[]);
        assert_eq!(records.added(), [2, 3, 0, 1].map(Card::Album));
    }

    /// The smallest file of a song.
    fn silence() -> Vec<u8> {
        let mut file = b"RIFF\x26\0\0\0WAVEfmt \x10\0\0\0\x01\0\x01\0".to_vec();
        file.extend([0x44, 0xac, 0, 0, 0x88, 0x58, 0x01, 0, 2, 0, 16, 0]);
        file.extend(b"data\x02\0\0\0\0\0");
        file
    }

    #[test]
    fn a_song_of_a_drive_is_put_in_the_list_of_the_server() {
        let drives = shelf("drive", "Dawn", &["Low"]);
        let mut server = shelf("server", "Dawn", &["Low", "High"]);
        let join = |server: &Shelf| Records::join(&drives, &[server], &Followed::default(), &[]);
        let records = join(&server);
        let tracks = records.tracks_of(&records.albums()[0]);
        assert_eq!(records.on_servers(&tracks[0]), ["server Dawn 1"]);
        let only_there = song(&Arc::default(), "High");
        assert_eq!(records.on_servers(&only_there), ["High"]);
        assert!(!records.is_in_list(&tracks[0]));
        for song in ["server Dawn 1", "server Dawn 2", "server Dawn 1"] {
            Listing::put_in_list(&mut server.playlists, song, true);
        }
        let records = join(&server);
        assert!(tracks.iter().all(|track| records.is_in_list(track)));
        assert_eq!(records.playlists()[0].tracks.len(), 2);
        for song in ["server Dawn 1", "server Dawn 2"] {
            Listing::put_in_list(&mut server.playlists, song, false);
        }
        assert!(join(&server).playlists().is_empty());
        let alone = Records::join(&drives, &[], &Followed::default(), &[]);
        assert!(alone.on_servers(&tracks[0]).is_empty());
        // It is then kept here.
        let list = ["gone", "drive Dawn 1"].map(str::to_owned);
        let alone = Records::join(&drives, &[], &Followed::default(), &list);
        assert!(alone.is_in_list(&tracks[0]));
        assert_eq!(alone.playlists()[0].tracks.len(), 1);
        Listing::put_in_list(&mut server.playlists, "server Dawn 1", true);
        let both = Records::join(&drives, &[&server], &Followed::default(), &list);
        assert_eq!(both.playlists()[0].tracks.len(), 1);
        // The server has two copies of the album.
        let mut copies = shelf("copy", "Dawn", &["Low"]);
        copies
            .tracks
            .extend(shelf("server", "Dawn", &["Low"]).tracks);
        let twice = join(&copies).on_servers(&tracks[0]);
        assert_eq!(twice, ["copy Dawn 1", "server Dawn 1"]);
    }
}
