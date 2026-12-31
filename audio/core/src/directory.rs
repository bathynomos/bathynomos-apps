//! Podcasts by their names, in the directories that anyone may ask: gpodder.net and fyyd.
//! Each has some that the other does not.

use std::panic::resume_unwind;
use std::thread;

use bathynomos_kit::http::{self, Result};
use serde::Deserialize;
use serde::de::DeserializeOwned;
use tracing::warn;
use ureq::Agent;
use url::Url;

const GPODDER: &str = "https://gpodder.net";
const FYYD: &str = "https://api.fyyd.de";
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
    gpodder: String,
    fyyd: String,
}

impl Default for Directory {
    fn default() -> Self {
        Self::at(GPODDER.to_owned(), FYYD.to_owned())
    }
}

#[derive(Deserialize)]
struct OfGpodder {
    url: String,
    title: String,
    author: Option<String>,
    logo_url: Option<String>,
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

impl Directory {
    /// The same directories at other addresses.
    pub fn at(gpodder: String, fyyd: String) -> Self {
        Self {
            agent: http::agent(),
            gpodder,
            fyyd,
        }
    }

    /// Those that these words name, the likeliest first. One directory that fails does not
    /// hide what the other has.
    pub fn find(&self, words: &str) -> Result<Vec<Suggestion>> {
        let (gpodder, fyyd) = thread::scope(|scope| {
            let fyyd = scope.spawn(|| self.in_fyyd(words));
            let gpodder = self.in_gpodder(words);
            let fyyd = fyyd.join().unwrap_or_else(|panic| resume_unwind(panic));
            (gpodder, fyyd)
        });
        let (gpodder, fyyd) = match (gpodder, fyyd) {
            (Err(error), Err(_)) => return Err(error),
            (gpodder, fyyd) => (or_none(gpodder), or_none(fyyd)),
        };
        // It is the one that knows where each podcast is now.
        Ok(together(words, fyyd, gpodder))
    }

    fn ask<T: DeserializeOwned>(&self, address: &str, query: &[(&str, &str)]) -> Result<T> {
        let request = self.agent.get(address);
        http::read(request.query_pairs(query.iter().copied()).call()?)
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
}

fn or_none(found: Result<Vec<Suggestion>>) -> Vec<Suggestion> {
    found.unwrap_or_else(|error| {
        warn!(%error, "a directory of podcasts does not answer");
        Vec::new()
    })
}

/// One of each in turn, those with all the words in their titles first. A podcast that both
/// have comes once, as the first list has it.
fn together(words: &str, one: Vec<Suggestion>, other: Vec<Suggestion>) -> Vec<Suggestion> {
    let mut all: Vec<(usize, String, Suggestion)> = Vec::new();
    let found = [one, other].into_iter();
    for (place, it) in found.flat_map(|it| it.into_iter().enumerate()) {
        let title = it.title.trim().to_lowercase();
        if Url::parse(&it.address).is_err() || title.is_empty() {
            continue;
        }
        match all.iter_mut().find(|(_, known, _)| *known == title) {
            Some((known, ..)) => *known = place.min(*known),
            None => all.push((place, title, it)),
        }
    }
    let words = words.to_lowercase();
    all.sort_by_key(|(place, title, _)| {
        let is_named = words.split_whitespace().all(|word| title.contains(word));
        (!is_named, *place)
    });
    all.into_iter().map(|(.., it)| it).take(MOST).collect()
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
    fn a_podcast_that_both_have_comes_once_and_what_is_named_first() {
        let found = together(
            "deep",
            vec![
                suggestion("Radio", "https://radio.example"),
                suggestion("The Deep Sea", "https://sea.example/1"),
                suggestion("Deep space", "nowhere"),
            ],
            vec![
                suggestion("the deep sea", "http://sea.example/1"),
                suggestion("Deep", "https://deep.example"),
            ],
        );
        let titles: Vec<_> = found.iter().map(|it| &*it.title).collect();
        assert_eq!(titles, ["The Deep Sea", "Deep", "Radio"]);
    }
}
