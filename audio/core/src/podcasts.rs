//! The podcasts that the listener follows, and what is known of them without a network.

use std::path::{Path, PathBuf};
use std::{fs, io};

use bathynomos_kit::http::{self, Error, Result};
use bathynomos_kit::{address, files};
use jiff::Timestamp;
use serde::{Deserialize, Serialize};
use tracing::warn;
use ureq::http::StatusCode;
use ureq::http::header::{ETAG, HeaderName, IF_MODIFIED_SINCE, IF_NONE_MATCH, LAST_MODIFIED};
use ureq::{Agent, ResponseExt as _};
use url::Url;
use uuid::Uuid;

use crate::feed::{self, Feed};
use crate::server::without_address;

/// How applications write that an address is one of a podcast.
const SCHEMES: [&str; 4] = ["feed", "itpc", "pcast", "podcast"];
/// How many times in a row a podcast can say that it is elsewhere.
const MOST_MOVES: usize = 4;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Podcast {
    /// The same wherever its feed goes.
    pub id: Uuid,
    pub feed: Feed,
    /// What came out since then is new to the listener.
    pub followed: Timestamp,
    /// Where the feed is. It can hold a key of the listener.
    address: Url,
    edition: Edition,
}

/// What tells whether a feed changed, as its server says it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
struct Edition {
    tag: Option<String>,
    date: Option<String>,
}

enum Answer {
    Same,
    Feed(Box<Feed>, Url, Edition),
    /// A page that leads to a feed.
    Page(Url),
}

fn ask(agent: &Agent, address: &Url, known: &Edition) -> Result<Answer> {
    let mut request = agent.get(address.as_str());
    let conditions = [
        (IF_NONE_MATCH, &known.tag),
        (IF_MODIFIED_SINCE, &known.date),
    ];
    for (name, value) in conditions {
        if let Some(value) = value {
            request = request.header(name, value);
        }
    }
    let answer = request.call().map_err(without_address)?;
    if answer.status() == StatusCode::NOT_MODIFIED {
        return Ok(Answer::Same);
    }
    let header = |name: HeaderName| {
        let value = answer.headers().get(name)?;
        Some(value.to_str().ok()?.to_owned())
    };
    let edition = Edition {
        tag: header(ETAG),
        date: header(LAST_MODIFIED),
    };
    let from = answer.get_uri().to_string();
    let base = Url::parse(&from).unwrap_or_else(|_| address.clone());
    let content = http::read_whole(answer)?;
    if let Some(feed) = Feed::read(&content, &base) {
        return Ok(Answer::Feed(Box::new(feed), address.clone(), edition));
    }
    let page = feed::of_page(&content, &base).filter(|it| it != address);
    page.map(Answer::Page).ok_or(Error::AnotherServer)
}

impl Podcast {
    /// The podcast at an address as someone types it: that of its feed, or that of a page
    /// that leads there.
    pub fn find(agent: &Agent, typed: &str) -> Result<Self> {
        address::first(addresses(typed).iter().map(|at| Self::at(agent, at)))
    }

    fn at(agent: &Agent, address: &str) -> Result<Self> {
        let address = Url::parse(address).map_err(|_| Error::AnotherServer)?;
        let mut answer = ask(agent, &address, &Edition::default())?;
        if let Answer::Page(feed) = answer {
            answer = ask(agent, &feed, &Edition::default())?;
        }
        let Answer::Feed(feed, address, edition) = answer else {
            return Err(Error::AnotherServer);
        };
        let mut found = Self {
            id: Uuid::new_v4(),
            feed: *feed,
            followed: Timestamp::now(),
            address,
            edition,
        };
        found.follow(agent);
        Ok(found)
    }

    /// Learns what is new in it, and tells whether something is.
    pub fn renew(&mut self, agent: &Agent) -> Result<bool> {
        match ask(agent, &self.address, &self.edition)? {
            Answer::Same => Ok(false),
            Answer::Page(_) => Err(Error::AnotherServer),
            Answer::Feed(feed, _, edition) => {
                let before = std::mem::replace(&mut self.feed, *feed);
                self.edition = edition;
                self.follow(agent);
                Ok(self.feed != before)
            }
        }
    }

    /// Goes to where the feed says that it is now, as long as there is one there.
    fn follow(&mut self, agent: &Agent) {
        for _ in 0..MOST_MOVES {
            let Some(next) = self.feed.moved_to.clone().filter(|it| *it != self.address) else {
                return;
            };
            match ask(agent, &next, &Edition::default()) {
                Ok(Answer::Feed(feed, address, edition)) => {
                    self.feed = *feed;
                    self.address = address;
                    self.edition = edition;
                }
                Ok(_) => return,
                Err(error) => {
                    warn!(%error, "a podcast is not where it says that it went");
                    return;
                }
            }
        }
    }

    /// Whether they are the same, however the listener came to them.
    fn is_same(&self, other: &Self) -> bool {
        let place = |it: &Self| {
            let address = it.address.as_str();
            address
                .split_once("://")
                .map(|(_, place)| place.trim_end_matches('/').to_owned())
        };
        place(self) == place(other)
    }
}

/// The addresses that a typed one can stand for, the likeliest first.
fn addresses(typed: &str) -> Vec<String> {
    let typed = typed.trim();
    let mut place = typed;
    if let Some((scheme, after)) = typed.split_once(':')
        && SCHEMES.iter().any(|it| it.eq_ignore_ascii_case(scheme))
    {
        place = after.trim_start_matches('/');
    }
    if let Some(bare) = place.strip_prefix("http://") {
        // Most have moved since such an address was written down.
        vec![format!("https://{bare}"), place.to_owned()]
    } else if place.contains("://") {
        vec![place.to_owned()]
    } else {
        // It may hold a key, which is not sent for all to read unless that was typed.
        vec![format!("https://{place}")]
    }
}

/// Those that the listener follows, each in a file of its own.
#[derive(Debug, Default)]
pub struct Podcasts {
    directory: PathBuf,
    /// By their titles.
    all: Vec<Podcast>,
}

impl Podcasts {
    /// Those of this directory. What cannot be read stays there.
    pub fn open(directory: PathBuf) -> Self {
        let mut podcasts = Self {
            directory,
            all: Vec::new(),
        };
        if let Err(error) = podcasts.read() {
            warn!(%error, "some podcasts are not read");
        }
        podcasts.sort();
        podcasts
    }

    fn read(&mut self) -> io::Result<()> {
        let entries = match fs::read_dir(&self.directory) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
            entries => entries?,
        };
        for entry in entries {
            let file = entry?.path();
            if file.extension().is_some_and(|it| it == "json") {
                match files::read_undamaged::<Podcast>(&file) {
                    Ok(podcast) => self.all.extend(podcast),
                    Err(error) => warn!(%error, "a podcast is not read"),
                }
            }
        }
        Ok(())
    }

    pub fn all(&self) -> &[Podcast] {
        &self.all
    }

    pub fn get(&self, id: Uuid) -> Option<&Podcast> {
        self.all.iter().find(|it| it.id == id)
    }

    /// Follows this podcast, and tells which it is: one that was followed already stays
    /// itself.
    pub fn follow(&mut self, podcast: Podcast) -> io::Result<Uuid> {
        if let Some(known) = self.all.iter().find(|it| it.is_same(&podcast)) {
            return Ok(known.id);
        }
        let id = podcast.id;
        files::keep(&self.file(id), &podcast)?;
        self.all.push(podcast);
        self.sort();
        Ok(id)
    }

    /// Takes what was learnt of a podcast, unless it is no longer followed.
    pub fn learn(&mut self, podcast: Podcast) -> io::Result<()> {
        let Some(place) = self.all.iter().position(|it| it.id == podcast.id) else {
            return Ok(());
        };
        if self.all[place] == podcast {
            return Ok(());
        }
        files::keep(&self.file(podcast.id), &podcast)?;
        self.all[place] = podcast;
        self.sort();
        Ok(())
    }

    pub fn leave(&mut self, id: Uuid) -> io::Result<()> {
        files::discard(&self.file(id))?;
        self.all.retain(|it| it.id != id);
        Ok(())
    }

    fn file(&self, id: Uuid) -> PathBuf {
        Path::new(&self.directory).join(format!("{id}.json"))
    }

    fn sort(&mut self) {
        self.all
            .sort_by_cached_key(|it| it.feed.title.to_lowercase());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_address_is_typed_or_comes_from_another_application() {
        let both = ["https://sea.example/feed", "http://sea.example/feed"];
        assert_eq!(addresses(" sea.example/feed "), both[..1]);
        assert_eq!(addresses("feed://sea.example/feed"), both[..1]);
        assert_eq!(addresses("feed:https://sea.example/feed"), both[..1]);
        assert_eq!(addresses("http://sea.example/feed"), both);
        assert_eq!(addresses("sea.example:8080")[0], "https://sea.example:8080");
    }
}
