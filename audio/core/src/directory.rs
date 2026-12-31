//! Podcasts by their names, in the directories that anyone may ask: Apple's, fyyd and
//! gpodder.net. Each has some that the others do not.

use std::panic::resume_unwind;
use std::thread;
use std::time::Duration;

use bathynomos_kit::http::{self, Result};
use serde::Deserialize;
use serde::de::DeserializeOwned;
use tracing::warn;
use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::is_combining_mark;
use ureq::Agent;
use url::Url;

const APPLE: &str = "https://itunes.apple.com";
const FYYD: &str = "https://api.fyyd.de";
const GPODDER: &str = "https://gpodder.net";
/// The listener waits for the slowest of them.
const ANSWER_WITHIN: Duration = Duration::from_secs(15);
/// The most that are shown.
const MOST: usize = 30;

/// A podcast that the listener could follow.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Suggestion {
    /// That of its feed.
    pub address: String,
    pub title: String,
    pub author: Option<String>,
    pub cover: Option<String>,
}

pub struct Directory {
    agent: Agent,
    apple: String,
    fyyd: String,
    gpodder: String,
}

impl Default for Directory {
    fn default() -> Self {
        Self::at(APPLE.to_owned(), FYYD.to_owned(), GPODDER.to_owned())
    }
}

#[derive(Deserialize)]
struct AnswerOfApple {
    results: Vec<OfApple>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct OfApple {
    /// Missing for those that are only heard at Apple's.
    feed_url: Option<String>,
    collection_name: String,
    artist_name: Option<String>,
    artwork_url600: Option<String>,
}

#[derive(Deserialize)]
struct AnswerOfFyyd {
    data: Vec<OfFyyd>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct OfFyyd {
    #[serde(rename = "xmlURL")]
    address: String,
    title: String,
    author: Option<String>,
    #[serde(rename = "layoutImageURL")]
    cover: Option<String>,
}

#[derive(Deserialize)]
struct OfGpodder {
    url: String,
    title: String,
    author: Option<String>,
    logo_url: Option<String>,
}

impl Directory {
    /// The same directories at other addresses.
    pub fn at(apple: String, fyyd: String, gpodder: String) -> Self {
        Self {
            agent: http::config()
                .timeout_global(Some(ANSWER_WITHIN))
                .build()
                .into(),
            apple,
            fyyd,
            gpodder,
        }
    }

    /// Those that these words name, the likeliest first. One directory that fails does not
    /// hide what the others have.
    pub fn find(&self, words: &str) -> Result<Vec<Suggestion>> {
        // The one that knows best where a podcast is now comes first.
        let answers = thread::scope(|scope| {
            [Self::in_apple, Self::in_fyyd, Self::in_gpodder]
                .map(|ask| scope.spawn(move || ask(self, words)))
                .map(|asked| asked.join().unwrap_or_else(|panic| resume_unwind(panic)))
        });
        let mut found = Vec::new();
        let mut failure = None;
        for answer in answers {
            match answer {
                Ok(suggestions) => found.push(suggestions),
                Err(error) => {
                    warn!(%error, "a directory of podcasts does not answer");
                    failure = Some(error);
                }
            }
        }
        match failure {
            Some(error) if found.is_empty() => Err(error),
            _ => Ok(together(&Sought::new(words), found)),
        }
    }

    fn ask<T: DeserializeOwned>(&self, address: &str, query: &[(&str, &str)]) -> Result<T> {
        let request = self.agent.get(address);
        http::read(request.query_pairs(query.iter().copied()).call()?)
    }

    /// Apple's wants every word as the podcast has it, and the last one is the likeliest to
    /// be another: it is asked again without it when nothing has them all.
    fn in_apple(&self, words: &str) -> Result<Vec<Suggestion>> {
        let sought = Sought::new(words);
        let mut found = self.ask_apple(words)?;
        if let Some(fewer) = without_last(words)
            && !found.iter().any(|it| sought.nearness(it) < Nearness::Other)
        {
            match self.ask_apple(fewer) {
                Ok(others) => found.extend(others),
                Err(error) => warn!(%error, "Apple's directory does not answer again"),
            }
        }
        Ok(found)
    }

    fn ask_apple(&self, words: &str) -> Result<Vec<Suggestion>> {
        let address = format!("{}/search", self.apple);
        let limit = MOST.to_string();
        let query = [("media", "podcast"), ("term", words), ("limit", &limit)];
        let found: AnswerOfApple = self.ask(&address, &query)?;
        let found = found.results.into_iter().filter_map(|it| {
            Some(Suggestion {
                address: it.feed_url?,
                title: it.collection_name,
                author: it.artist_name,
                cover: it.artwork_url600,
            })
        });
        Ok(found.collect())
    }

    fn in_fyyd(&self, words: &str) -> Result<Vec<Suggestion>> {
        let address = format!("{}/0.2/search/podcast", self.fyyd);
        let count = MOST.to_string();
        let found: AnswerOfFyyd = self.ask(&address, &[("term", words), ("count", &count)])?;
        let found = found.data.into_iter().map(|it| Suggestion {
            address: it.address,
            title: it.title,
            author: it.author,
            cover: it.cover,
        });
        Ok(found.collect())
    }

    fn in_gpodder(&self, words: &str) -> Result<Vec<Suggestion>> {
        let address = format!("{}/search.json", self.gpodder);
        let found: Vec<OfGpodder> = self.ask(&address, &[("q", words)])?;
        let found = found.into_iter().map(|it| Suggestion {
            address: it.url,
            title: it.title,
            author: it.author,
            cover: it.logo_url,
        });
        Ok(found.collect())
    }
}

fn without_last(words: &str) -> Option<&str> {
    let words = words.trim_end_matches(|letter: char| !letter.is_alphanumeric());
    let (fewer, _) = words.trim_start().rsplit_once(char::is_whitespace)?;
    let fewer = fewer.trim_end();
    fewer.contains(char::is_whitespace).then_some(fewer)
}

/// Words as they are compared: small letters without accents, and a space for all that is
/// no part of a word.
fn plain(text: &str) -> String {
    let mut plain = String::new();
    let letters = text.nfkd().collect::<String>().to_lowercase();
    // Together again, the marks that are no accents stay with their letters.
    for letter in letters.chars().filter(|it| !is_accent(*it)).nfc() {
        match letter {
            'œ' => plain.push_str("oe"),
            'æ' => plain.push_str("ae"),
            'ß' => plain.push_str("ss"),
            'ø' => plain.push('o'),
            'ł' => plain.push('l'),
            _ if letter.is_alphanumeric() || is_combining_mark(letter) => plain.push(letter),
            _ => plain.push(' '),
        }
    }
    plain.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Whether it may be left out as one types: the accents of Latin, Greek and Cyrillic, and
/// the short vowels of Arabic.
fn is_accent(mark: char) -> bool {
    matches!(mark, '\u{300}'..='\u{36f}' | '\u{64b}'..='\u{652}')
}

#[derive(Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Nearness {
    ByTitle,
    ByTitleAndAuthor,
    Other,
}

/// The words of the listener.
struct Sought(String);

impl Sought {
    fn new(words: &str) -> Self {
        Self(plain(words))
    }

    fn nearness(&self, it: &Suggestion) -> Nearness {
        let title = plain(&it.title);
        if self.is_in(&title) {
            return Nearness::ByTitle;
        }
        let author = plain(it.author.as_deref().unwrap_or_default());
        if self.is_in(&format!("{title} {author}")) {
            Nearness::ByTitleAndAuthor
        } else {
            Nearness::Other
        }
    }

    /// Whether these have all the words, or some that lack no more than their endings.
    fn is_in(&self, others: &str) -> bool {
        self.0.split(' ').all(|word| {
            others.contains(word) || others.split(' ').any(|other| is_ending_of(word, other))
        })
    }
}

/// Whether a word is this shorter one with an ending, such as that of a plural.
fn is_ending_of(word: &str, shorter: &str) -> bool {
    shorter.chars().count() > 2
        && word
            .strip_prefix(shorter)
            .is_some_and(|ending| ending.chars().count() <= 2)
}

/// One of each in turn, those that are named first. A podcast that several have comes once,
/// as the first of them has it.
fn together(sought: &Sought, found: Vec<Vec<Suggestion>>) -> Vec<Suggestion> {
    let mut all: Vec<(usize, Suggestion)> = Vec::new();
    for (place, it) in found.into_iter().flat_map(|it| it.into_iter().enumerate()) {
        if Url::parse(&it.address).is_err() || it.title.trim().is_empty() {
            continue;
        }
        match all.iter_mut().find(|(_, known)| is_same(known, &it)) {
            Some((known, _)) => *known = place.min(*known),
            None => all.push((place, it)),
        }
    }
    all.sort_by_key(|(place, it)| (sought.nearness(it), *place));
    all.into_iter().map(|(_, it)| it).take(MOST).collect()
}

/// Whether both are one podcast: two may have the same title, but not the same author. Some
/// directories add an address to the name of an author.
fn is_same(one: &Suggestion, other: &Suggestion) -> bool {
    let title = |it: &Suggestion| it.title.trim().to_lowercase();
    let author = |it: &Suggestion| plain(it.author.as_deref().unwrap_or_default());
    let (author, other_author) = (author(one), author(other));
    let is_same_author = author.starts_with(&other_author) || other_author.starts_with(&author);
    one.address == other.address || is_same_author && title(one) == title(other)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn suggestion(title: &str, address: &str) -> Suggestion {
        Suggestion {
            address: address.to_owned(),
            title: title.to_owned(),
            author: None,
            cover: None,
        }
    }

    #[test]
    fn a_podcast_that_several_have_comes_once_and_what_is_named_first() {
        let found = together(
            &Sought::new("deep"),
            vec![
                vec![
                    suggestion("Radio", "https://radio.example"),
                    suggestion("The Deep Sea", "https://sea.example/1"),
                    suggestion("Deep space", "nowhere"),
                ],
                vec![
                    suggestion("the deep sea", "http://sea.example/1"),
                    suggestion("Deep", "https://deep.example"),
                ],
            ],
        );
        let titles: Vec<_> = found.iter().map(|it| &*it.title).collect();
        assert_eq!(titles, ["The Deep Sea", "Deep", "Radio"]);
    }

    #[test]
    fn two_podcasts_of_one_title_are_told_apart_by_their_authors() {
        let by = |author: &str, address: &str| Suggestion {
            author: Some(author.to_owned()),
            ..suggestion("Tides", address)
        };
        let ada = by("Ada", "https://ada.example");
        let bo = by("Bo", "https://bo.example");
        let again = by("Ada (ada@sea.example)", "http://ada.example/feed");
        let found = together(
            &Sought::new("tides"),
            vec![vec![ada.clone(), bo.clone()], vec![again]],
        );
        assert_eq!(found, [ada, bo]);
    }

    #[test]
    fn a_podcast_is_near_without_its_accents_or_with_other_endings() {
        let nearness = |words, title| {
            let by_ada = Suggestion {
                author: Some("Ada".to_owned()),
                ..suggestion(title, "https://sea.example")
            };
            Sought::new(words).nearness(&by_ada)
        };
        let named = [
            ("fete d'ete", "La Fête d’été"),
            ("Fête des mers", "fete des mer"),
            ("coeur", "Au Cœur de la mer"),
            ("tid", "Tides"),
            ("ラジオ", "深海ラジオ"),
            ("ΟΔΟΣ", "Οδός"),
            ("deep", "𝐃𝐞𝐞𝐩"),
        ];
        for (words, title) in named {
            assert_eq!(nearness(words, title), Nearness::ByTitle, "{words}");
        }
        assert_eq!(nearness("tides ada", "Tides"), Nearness::ByTitleAndAuthor);
        for (words, title) in [
            ("deep sea", "Deep space"),
            ("seaside", "The sea"),
            ("कि", "का"),
        ] {
            assert_eq!(nearness(words, title), Nearness::Other, "{words}");
        }
    }

    #[test]
    fn the_last_word_is_left_out_with_what_follows_it() {
        assert_eq!(without_last("the deep seas ?"), Some("the deep"));
        assert_eq!(without_last("deep seas"), None);
        assert_eq!(without_last(" ? "), None);
    }
}
