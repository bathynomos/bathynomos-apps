//! The songs that the listener has, by album and by artist.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::time::Duration;

use jiff::Timestamp;
use serde::{Deserialize, Deserializer, Serialize};

use crate::book::{Book, File, Mark};

/// The most that a row shows.
pub const ALBUMS_PER_ROW: usize = 20;

/// What a sound is listened to as.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Kind {
    #[default]
    Music,
    /// A part of a book, or all of it.
    Book,
    /// Of a podcast.
    Episode,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Song {
    pub id: String,
    pub kind: Kind,
    pub title: String,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub album_artist: Option<String>,
    #[serde(default, alias = "genre", deserialize_with = "names")]
    pub genres: Vec<String>,
    pub disc: Option<u32>,
    pub track: Option<u32>,
    pub year: Option<u32>,
    pub length: Duration,
    /// When its server first had it, where it tells.
    pub added: Option<Timestamp>,
    /// How many times its server saw the listener play it, and when they last did.
    #[serde(default)]
    pub plays: u32,
    #[serde(default)]
    pub played: Option<Timestamp>,
    /// When an episode came out.
    pub published: Option<Timestamp>,
    /// What the server calls its cover. That of a song of a drive is looked for
    /// beside it.
    pub cover: Option<String>,
    /// Where the song is kept, without the directory of its disc: songs of one
    /// album stay together there, even when nothing tells who made it.
    pub shelf: String,
    /// What a server tells of a file of a book; `None` when it is to be read in the file.
    pub in_book: Option<InBook>,
}

/// A download that is older than version 0.5 has one name at most.
fn names<'de, D: Deserializer<'de>>(names: D) -> Result<Vec<String>, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Names {
        All(Vec<String>),
        One(Option<String>),
    }
    Ok(match Names::deserialize(names)? {
        Names::All(names) => names,
        Names::One(name) => name.into_iter().collect(),
    })
}

/// A file among the others of its book, which may not all be there.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct InBook {
    /// The chapters that the file has.
    pub marks: Vec<Mark>,
    /// Where the file starts in the book.
    pub start: Duration,
    /// That of the whole book.
    pub length: Duration,
}

/// A file with the chapters that are known without reading it.
impl From<&Song> for File {
    fn from(song: &Song) -> Self {
        let marks = song.in_book.as_ref().map(|it| it.marks.clone());
        Self {
            id: song.id.clone(),
            title: song.title.clone(),
            length: song.length,
            marks: marks.unwrap_or_default(),
        }
    }
}

/// The book that its files make, before anything is read in them.
impl From<&Album> for Book {
    fn from(album: &Album) -> Self {
        let songs = &album.songs;
        let told = songs
            .iter()
            .map(|song| Some((song.in_book.as_ref()?, song)));
        let Some(told) = told.collect::<Option<Vec<_>>>() else {
            return Self::new(songs.iter().map(File::from).collect());
        };
        let length = told.iter().map(|(in_book, _)| in_book.length).max();
        let files = told
            .into_iter()
            .map(|(in_book, song)| (in_book.start, song.into()));
        Self::within(files.collect(), length.unwrap_or_default())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Album {
    /// That of its first song, which has its cover.
    pub id: String,
    /// `None` for songs outside any album.
    pub title: Option<String>,
    /// `None` when it has several, or none is known.
    pub artist: Option<String>,
    pub has_several_artists: bool,
    pub year: Option<u32>,
    /// That of all its songs.
    pub length: Duration,
    /// In the order of the album, disc after disc.
    pub songs: Vec<Song>,
}

/// What tells an album apart.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Clue {
    /// The name of one of its songs.
    Song(String),
    /// Its [shelf](Song::shelf), when it is alone there.
    Shelf(String),
}

/// Sorted by name.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Library {
    pub albums: Vec<Album>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Artist {
    pub name: String,
    /// Their places in the library, the latest first.
    pub albums: Vec<usize>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Genre {
    pub name: String,
    /// The places in the library of the albums that have some of it.
    pub albums: Vec<usize>,
    /// Its songs, album after album.
    pub songs: Vec<String>,
}

impl Library {
    pub fn new(songs: impl IntoIterator<Item = Song>) -> Self {
        let mut albums = BTreeMap::<_, Vec<Song>>::new();
        for song in songs {
            let title = song.album.as_deref().map(str::to_lowercase);
            let maker = match &song.album_artist {
                Some(artist) => (Some(artist.to_lowercase()), None),
                None => (None, Some(song.shelf.clone())),
            };
            albums.entry((title, maker)).or_default().push(song);
        }
        let mut albums: Vec<_> = albums
            .into_values()
            .flat_map(split_namesakes)
            .filter_map(album)
            .collect();
        // Songs outside any album come last.
        albums.sort_by_cached_key(|album| {
            let name = album.title.as_deref().map(sort_key);
            (name.is_none(), name, album.artist.as_deref().map(sort_key))
        });
        Self { albums }
    }

    /// Those who made an album, sorted by name.
    pub fn artists(&self) -> Vec<Artist> {
        let mut artists = BTreeMap::<_, Artist>::new();
        for (index, album) in self.albums.iter().enumerate() {
            let Some(name) = &album.artist else {
                continue;
            };
            let artist = artists.entry(sort_key(name)).or_insert_with(|| Artist {
                name: name.clone(),
                albums: Vec::new(),
            });
            artist.albums.push(index);
        }
        let mut artists: Vec<_> = artists.into_values().collect();
        for artist in &mut artists {
            let year = |index: &usize| self.albums.get(*index)?.year;
            artist
                .albums
                .sort_by_key(|index| std::cmp::Reverse(year(index)));
        }
        artists
    }

    /// Those that some songs have, sorted by name.
    pub fn genres(&self) -> Vec<Genre> {
        let mut genres = BTreeMap::<_, Genre>::new();
        for (index, album) in self.albums.iter().enumerate() {
            for song in &album.songs {
                for name in &song.genres {
                    let genre = genres.entry(sort_key(name)).or_insert_with(|| Genre {
                        name: name.clone(),
                        albums: Vec::new(),
                        songs: Vec::new(),
                    });
                    if genre.albums.last() != Some(&index) {
                        genre.albums.push(index);
                    }
                    if genre.songs.last() != Some(&song.id) {
                        genre.songs.push(song.id.clone());
                    }
                }
            }
        }
        genres.into_values().collect()
    }

    /// The places of the albums that these clues lead to, each once and in the
    /// same order.
    pub fn row(&self, clues: &[Clue]) -> Vec<usize> {
        let places = self.places();
        let mut known = HashSet::new();
        let found = clues.iter().filter_map(|clue| places.get(clue).copied());
        found
            .filter(|&index| known.insert(index))
            .take(ALBUMS_PER_ROW)
            .collect()
    }

    /// The place of the album that each clue leads to.
    pub fn places(&self) -> HashMap<Clue, usize> {
        let mut places = HashMap::new();
        for (index, album) in self.albums.iter().enumerate() {
            for song in &album.songs {
                places
                    .entry(Clue::Shelf(song.shelf.clone()))
                    .or_insert(index);
                places.insert(Clue::Song(song.id.clone()), index);
            }
        }
        places
    }

    pub fn songs(&self) -> impl Iterator<Item = &Song> {
        self.albums.iter().flat_map(|album| &album.songs)
    }
}

/// Two albums of one artist can have the same title: then the same place in the
/// album is taken twice, on two shelves.
fn split_namesakes(songs: Vec<Song>) -> Vec<Vec<Song>> {
    let mut places = HashMap::new();
    let is_one_album = songs
        .iter()
        .filter(|song| song.track.is_some())
        .all(|song| *places.entry(place(song)).or_insert(&song.shelf) == &song.shelf);
    if is_one_album {
        return vec![songs];
    }
    let mut albums = BTreeMap::<_, Vec<_>>::new();
    for song in songs {
        albums.entry(song.shelf.clone()).or_default().push(song);
    }
    albums.into_values().collect()
}

/// The disc and the number. A song without a number comes after those that have
/// one.
fn place(song: &Song) -> (u32, u32) {
    (song.disc.unwrap_or(1), song.track.unwrap_or(u32::MAX))
}

fn album(mut songs: Vec<Song>) -> Option<Album> {
    songs.sort_by(|one, other| {
        place(one)
            .cmp(&place(other))
            .then_with(|| sort_key(&one.title).cmp(&sort_key(&other.title)))
    });
    let first = songs.first()?;
    let maker = |song: &Song| song.album_artist.clone().or_else(|| song.artist.clone());
    let artist = maker(first);
    let makers = songs.iter().map(|song| Some(maker(song)?.to_lowercase()));
    let makers: HashSet<_> = makers.collect();
    Some(Album {
        id: first.id.clone(),
        title: first.album.clone(),
        artist: artist.filter(|_| makers.len() == 1),
        has_several_artists: makers.iter().flatten().count() > 1,
        length: songs.iter().map(|song| song.length).sum(),
        year: songs.iter().filter_map(|song| song.year).max(),
        songs,
    })
}

/// What names are sorted by: without case, nor the article before the name of a
/// band, and the numbers in them by what they are worth.
pub fn sort_key(name: &str) -> String {
    let name = name.to_lowercase();
    let mut bare = name.strip_prefix("the ").unwrap_or(&name);
    let mut key = String::with_capacity(name.len());
    while let Some(start) = bare.find(|it: char| it.is_ascii_digit()) {
        let (before, from) = bare.split_at(start);
        let end = from.find(|it: char| !it.is_ascii_digit());
        let (number, after) = from.split_at(end.unwrap_or(from.len()));
        key.push_str(before);
        key.push_str(&format!("{number:0>9}"));
        bare = after;
    }
    key + bare
}

#[cfg(test)]
mod tests {
    use super::*;

    fn song(title: &str, artist: &str, album: &str, track: u32) -> Song {
        Song {
            id: title.into(),
            title: title.into(),
            artist: Some(artist.into()),
            album: Some(album.into()),
            track: Some(track),
            shelf: album.into(),
            ..Song::default()
        }
    }

    fn titles(album: &Album) -> Vec<&str> {
        album.songs.iter().map(|song| &*song.title).collect()
    }

    #[test]
    fn a_song_that_was_copied_by_an_older_version_keeps_its_genre() -> serde_json::Result<()> {
        let new = Song {
            genres: vec!["Jazz".into()],
            ..song("Dawn", "Ada", "Sea", 1)
        };
        let mut kept = serde_json::to_value(&new)?;
        assert_eq!(serde_json::from_value::<Song>(kept.clone())?, new);
        for (genre, genres) in [(Some("Jazz"), &new.genres[..]), (None, &[])] {
            let fields = kept.as_object_mut().into_iter();
            for fields in fields {
                fields.remove("genres");
                fields.insert("genre".into(), genre.into());
            }
            assert_eq!(serde_json::from_value::<Song>(kept.clone())?.genres, genres);
        }
        Ok(())
    }

    #[test]
    fn an_album_goes_disc_after_disc() {
        let on_disc = |disc, song| Song {
            disc: Some(disc),
            ..song
        };
        let library = Library::new([
            on_disc(2, song("C", "Ada", "Tides", 1)),
            on_disc(1, song("B", "Ada", "Tides", 2)),
            song("A", "Ada", "tides", 1),
        ]);
        // The third has the same title, on another shelf.
        assert_eq!(library.albums.len(), 2);
        let library = Library::new(library.songs().cloned().map(|song| Song {
            shelf: "one".into(),
            ..song
        }));
        assert_eq!(library.albums.len(), 1);
        assert_eq!(titles(&library.albums[0]), ["A", "B", "C"]);
    }

    #[test]
    fn a_compilation_is_one_album_without_an_artist() {
        let library = Library::new([song("A", "Ada", "Hits", 1), song("B", "Bo", "Hits", 2)]);
        assert_eq!(library.albums.len(), 1);
        assert_eq!(library.albums[0].artist, None);
        assert!(library.albums[0].has_several_artists);
        assert_eq!(library.artists(), []);
    }

    #[test]
    fn an_album_whose_artist_is_unknown_does_not_have_several() {
        let by_nobody = Song {
            artist: None,
            ..song("A", "", "Hits", 1)
        };
        let library = Library::new([by_nobody, song("B", "Bo", "Hits", 2)]);
        assert_eq!(library.albums[0].artist, None);
        assert!(!library.albums[0].has_several_artists);
    }

    #[test]
    fn two_albums_with_the_same_title_stay_apart() {
        let by = |artist: &str, song| Song {
            album_artist: Some(artist.into()),
            shelf: String::new(),
            ..song
        };
        let library = Library::new([
            by("Bo", song("B", "Bo", "Greatest Hits", 1)),
            by("Ada", song("A", "Ada and Bo", "Greatest Hits", 1)),
        ]);
        let artists: Vec<_> = library.artists().into_iter().map(|it| it.name).collect();
        assert_eq!(artists, ["Ada", "Bo"]);
    }

    #[test]
    fn two_albums_of_an_artist_with_the_same_title_stay_apart() {
        let of = |shelf: &str, song| Song {
            album_artist: Some("Ada".into()),
            shelf: shelf.into(),
            ..song
        };
        // Only one says that it has a single disc.
        let blue = [1, 2].map(|track| Song {
            disc: Some(1),
            ..of("blue", song("Blue", "Ada", "Ada", track))
        });
        let green = [1, 2].map(|track| of("green", song("Green", "Ada", "Ada", track)));
        let library = Library::new(blue.into_iter().chain(green));
        let albums: Vec<_> = library.albums.iter().map(titles).collect();
        assert_eq!(albums, [["Blue"; 2], ["Green"; 2]]);
    }

    #[test]
    fn a_row_shows_each_album_once() {
        let library = Library::new([
            song("A", "Ada", "Tides", 1),
            song("B", "Ada", "Tides", 2),
            song("C", "Bo", "Moon", 1),
        ]);
        let of_song = |title: &str| {
            let song = library.songs().find(|song| song.title == title);
            Clue::Song(song.map(|song| song.id.clone()).unwrap_or_default())
        };
        let clues = [
            of_song("C"),
            of_song("B"),
            of_song("A"),
            Clue::Song("gone".into()),
        ];
        let row: Vec<_> = library
            .row(&clues)
            .into_iter()
            .map(|index| titles(&library.albums[index]))
            .collect();
        assert_eq!(row, [vec!["C"], vec!["A", "B"]]);
    }

    #[test]
    fn an_artist_written_in_two_ways_is_one() {
        let by = |artist: &str, song| Song {
            album_artist: Some(artist.into()),
            ..song
        };
        let library = Library::new([
            by("Ada", song("A", "Ada", "Tides", 1)),
            by("ADA", song("B", "Ada", "Tides", 2)),
        ]);
        assert_eq!(library.artists().len(), 1);
        assert_eq!(library.albums[0].artist.as_deref(), Some("Ada"));
    }

    #[test]
    fn a_genre_has_the_albums_and_the_songs_that_tell_it() {
        let of = |genres: &[&str], song| Song {
            genres: genres.iter().map(|it| (*it).to_owned()).collect(),
            ..song
        };
        let library = Library::new([
            of(&["Jazz", "Folk"], song("A", "Ada", "Dawn", 1)),
            of(&["jazz"], song("B", "Ada", "Dawn", 2)),
            of(&["Jazz"], song("C", "Bo", "Moon", 1)),
            song("D", "Bo", "Moon", 2),
        ]);
        let genres = library.genres();
        let told = genres
            .iter()
            .map(|it| (&*it.name, &*it.albums, it.songs.len()));
        let expected = [("Folk", &[0][..], 1), ("Jazz", &[0, 1], 3)];
        assert_eq!(told.collect::<Vec<_>>(), expected);
    }

    #[test]
    fn names_are_sorted_without_their_article_and_loose_songs_come_last() {
        let loose = Song {
            album: None,
            ..song("Loose", "Ada", "", 1)
        };
        let library = Library::new([
            loose,
            song("A", "The Zebras", "The Moon", 1),
            song("B", "The Zebras", "Night", 1),
            song("C", "Ada", "Night 10", 1),
            song("D", "Ada", "Night 9", 1),
        ]);
        let albums = library.albums.iter().map(|it| it.title.as_deref());
        let expected = [
            Some("The Moon"),
            Some("Night"),
            Some("Night 9"),
            Some("Night 10"),
            None,
        ];
        assert_eq!(albums.collect::<Vec<_>>(), expected);
    }

    #[test]
    fn the_latest_album_of_an_artist_comes_first() {
        let of = |year, song| Song {
            year: Some(year),
            ..song
        };
        let library = Library::new([
            of(1999, song("A", "Ada", "Dawn", 1)),
            of(2005, song("B", "Ada", "Dusk", 1)),
        ]);
        let years: Vec<_> = library.artists()[0]
            .albums
            .iter()
            .map(|&index| library.albums[index].year)
            .collect();
        assert_eq!(years, [Some(2005), Some(1999)]);
    }
}
