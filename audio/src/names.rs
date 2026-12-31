//! What a name that is typed finds.

use bathynomos_audio_core::library::{Album, Artist, Library};
use bathynomos_kit::words::{has_word, words_of};

/// The most of each that is found: past them, another letter is faster.
const MOST_CARDS: usize = 20;
const MOST_SONGS: usize = 30;

/// The names of what the listener has, as [`words_of`] gives them.
#[derive(Debug, Default)]
pub struct Names {
    artists: Vec<String>,
    /// The title of each, then its artist.
    albums: Vec<(String, String)>,
    /// The place of the album of each, its own there, and its title.
    songs: Vec<(usize, usize, String)>,
    /// The title of each, then its author.
    books: Vec<(String, String)>,
    /// The title of each, then its podcast.
    episodes: Vec<(String, String)>,
    podcasts: Vec<(String, String)>,
}

impl Names {
    pub fn of(library: &Library, artists: &[Artist], books: &[Album], episodes: &[Album]) -> Self {
        let albums = library.albums.iter();
        let words = |name: &Option<String>| words_of(name.as_deref().unwrap_or_default());
        let works = |albums: &[Album]| {
            let albums = albums.iter();
            let names = albums.map(|it| (words(&it.title), words(&it.artist)));
            names.collect()
        };
        let songs = albums.clone().enumerate().flat_map(|(place, album)| {
            let songs = album.songs.iter().enumerate();
            songs.map(move |(song, it)| (place, song, words_of(&it.title)))
        });
        Self {
            artists: artists.iter().map(|it| words_of(&it.name)).collect(),
            songs: songs.collect(),
            albums: works(&library.albums),
            books: works(books),
            episodes: works(episodes),
            podcasts: Vec::new(),
        }
    }

    /// The titles and the authors of the podcasts, in their order.
    pub fn learn_podcasts<'a>(&mut self, all: impl Iterator<Item = (&'a str, Option<&'a str>)>) {
        let all =
            all.map(|(title, author)| (words_of(title), words_of(author.unwrap_or_default())));
        self.podcasts = all.collect();
    }

    /// Those whose name has a word that starts as `text`, which is as [`words_of`]
    /// gives it.
    pub fn artists(&self, text: &str) -> Vec<usize> {
        let ranks = self.artists.iter().map(|name| rank(name, text));
        best(ranks.enumerate(), MOST_CARDS)
    }

    /// Those with such a title, then those of such an artist.
    pub fn albums(&self, text: &str) -> Vec<usize> {
        works(&self.albums, text)
    }

    /// The same among the books.
    pub fn books(&self, text: &str) -> Vec<usize> {
        works(&self.books, text)
    }

    pub fn podcasts(&self, text: &str) -> Vec<usize> {
        works(&self.podcasts, text)
    }

    /// Those with such a title, by their places after the books.
    pub fn episodes(&self, text: &str) -> Vec<usize> {
        let ranks = self.episodes.iter().map(|(title, _)| rank(title, text));
        let episodes = best(ranks.enumerate(), MOST_CARDS).into_iter();
        episodes.map(|place| self.books.len() + place).collect()
    }

    pub fn songs(&self, text: &str) -> Vec<(usize, usize)> {
        let songs = self.songs.iter();
        let ranks = songs.map(|(album, song, title)| ((*album, *song), rank(title, text)));
        best(ranks, MOST_SONGS)
    }
}

fn works(works: &[(String, String)], text: &str) -> Vec<usize> {
    let ranks = works
        .iter()
        .map(|(title, maker)| rank(title, text).or_else(|| rank(maker, text).map(|rank| 2 + rank)));
    best(ranks.enumerate(), MOST_CARDS)
}

/// How well a name has a word that starts as `text`: the names that start so come
/// first.
fn rank(name: &str, text: &str) -> Option<u8> {
    // "AC/DC" is also written in one word.
    let is_joined = || {
        let mut letters = name.chars().filter(|letter| *letter != ' ');
        let mut wanted = text.chars().filter(|letter| *letter != ' ');
        wanted.all(|letter| letters.next() == Some(letter))
    };
    if name.starts_with(text) || is_joined() {
        Some(0)
    } else {
        has_word(name, text).then_some(1)
    }
}

/// Those of the lowest ranks, in the order of the records for each.
fn best<T>(ranks: impl Iterator<Item = (T, Option<u8>)>, most: usize) -> Vec<T> {
    let mut found: Vec<_> = ranks.filter_map(|(it, rank)| Some((rank?, it))).collect();
    found.sort_by_key(|(rank, _)| *rank);
    found.into_iter().map(|(_, it)| it).take(most).collect()
}
