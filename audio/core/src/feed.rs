//! What the feed of a podcast says, as far as an application uses it.

use std::borrow::Cow;
use std::collections::HashSet;
use std::time::Duration;

use encoding_rs::{Encoding, UTF_8};
use jiff::Timestamp;
use jiff::fmt::rfc2822;
use quick_xml::escape::unescape;
use quick_xml::events::{BytesStart, Event};
use quick_xml::{Reader, XmlVersion};
use serde::{Deserialize, Serialize};
use url::Url;

use crate::book::Mark;

/// Elements within one another, more than in any feed.
const DEEPEST: usize = 64;
/// What ends a line of a text written in HTML.
const BREAKS: [&str; 9] = ["br", "p", "div", "li", "h1", "h2", "h3", "h4", "tr"];

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Feed {
    pub title: String,
    pub author: Option<String>,
    /// Without marks.
    pub about: String,
    pub cover: Option<Url>,
    /// Where the podcast says that it is from now on.
    pub moved_to: Option<Url>,
    /// They follow one another, so that one listens from the first.
    pub is_serial: bool,
    /// In the order of the feed: the latest first, for most.
    pub episodes: Vec<Episode>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Episode {
    /// The same in this feed whatever changes, and no other has it.
    pub id: String,
    pub title: String,
    pub sound: Option<Url>,
    pub published: Option<Timestamp>,
    /// Zero when it is not told.
    pub length: Duration,
    /// Its own, when it is not that of the podcast.
    pub cover: Option<Url>,
    /// Those written in the feed.
    pub marks: Vec<Mark>,
    /// What tells its chapters, when the feed does not.
    pub chapters: Option<Url>,
}

impl Feed {
    /// What was read at the address `base`. `None` when it is not a podcast.
    pub fn read(xml: &[u8], base: &Url) -> Option<Self> {
        let xml = text_of(xml);
        let mut reader = Reader::from_str(&xml);
        let config = reader.config_mut();
        config.allow_dangling_amp = true;
        config.expand_empty_elements = true;
        let mut feed = Self::default();
        let mut episode: Option<Episode> = None;
        let mut within: Vec<String> = Vec::new();
        let mut text = String::new();
        loop {
            match reader.read_event().ok()? {
                Event::Text(part) => text.push_str(&part.xml10_content()),
                Event::CData(part) => text.push_str(&part.xml10_content()),
                Event::GeneralRef(entity) => {
                    if let Ok(it) = unescape(&format!("&{};", &*entity)) {
                        text.push_str(&it);
                    }
                }
                Event::Start(tag) => {
                    let name = tag.name().as_ref().to_owned();
                    if (within.is_empty() && name != "rss") || within.len() == DEEPEST {
                        return None;
                    }
                    if within.len() == 2 && name == "item" {
                        episode = Some(Episode::default());
                    }
                    match &mut episode {
                        Some(episode) => episode.open(&name, &tag, base),
                        None if within.len() == 2 && name == "itunes:image" => {
                            feed.cover = address(&tag, "href", base).or(feed.cover);
                        }
                        None => {}
                    }
                    text.clear();
                    within.push(name);
                }
                Event::End(_) => {
                    let name = within.pop()?;
                    let said = text.trim();
                    match (within.len(), &mut episode) {
                        (0, _) => return Some(feed.checked()),
                        (2, last) if name == "item" => feed.episodes.extend(last.take()),
                        (3, Some(episode)) => episode.learn(&name, said),
                        (2, None) => feed.learn(&name, said, base),
                        (3, None) if within[2] == "image" && name == "url" => {
                            feed.cover = feed.cover.or_else(|| within_reach(base, said));
                        }
                        _ => {}
                    }
                    text.clear();
                }
                Event::Eof => return None,
                _ => {}
            }
        }
    }

    fn learn(&mut self, name: &str, said: &str, base: &Url) {
        match name {
            "title" => self.title = plain(said),
            "itunes:author" => self.author = some(said),
            "description" => self.about = plain(said),
            "itunes:summary" if self.about.is_empty() => self.about = plain(said),
            "itunes:type" => self.is_serial = said.eq_ignore_ascii_case("serial"),
            "itunes:new-feed-url" => {
                self.moved_to = within_reach(base, said).filter(|it| it != base);
            }
            _ => {}
        }
    }

    /// Without what cannot be heard, nor what comes twice.
    fn checked(mut self) -> Self {
        let mut known = HashSet::new();
        self.episodes.retain_mut(|episode| {
            let Some(sound) = &episode.sound else {
                return false;
            };
            if episode.id.is_empty() {
                sound.as_str().clone_into(&mut episode.id);
            }
            known.insert(episode.id.clone())
        });
        self
    }
}

impl Episode {
    fn open(&mut self, name: &str, tag: &BytesStart<'_>, base: &Url) {
        match name {
            "enclosure" => {
                let kind = attribute(tag, "type").unwrap_or_default();
                let address = address(tag, "url", base);
                if self.sound.is_none() && !kind.starts_with("image/") {
                    self.sound = address;
                }
            }
            "itunes:image" => self.cover = address(tag, "href", base),
            "podcast:chapters" => self.chapters = address(tag, "url", base),
            "psc:chapter" => self.marks.extend(mark(tag)),
            _ => {}
        }
    }

    fn learn(&mut self, name: &str, said: &str) {
        match name {
            "guid" => said.clone_into(&mut self.id),
            "title" => self.title = plain(said),
            "itunes:title" if self.title.is_empty() => self.title = plain(said),
            "pubDate" => self.published = date(said),
            "itunes:duration" => self.length = length(said).unwrap_or_default(),
            _ => {}
        }
    }
}

/// In the encoding that the document says it is written in.
fn text_of(xml: &[u8]) -> Cow<'_, str> {
    let head = xml.split(|it| *it == b'>').next().unwrap_or_default();
    let said = String::from_utf8_lossy(head);
    let label = said.split_once("encoding").and_then(|(_, after)| {
        let said = after.trim_start().strip_prefix('=')?.trim_start();
        said.split(['\'', '"']).nth(1)
    });
    let encoding = label.and_then(|it| Encoding::for_label(it.as_bytes()));
    encoding.unwrap_or(UTF_8).decode(xml).0
}

/// The feed that a page on the web leads to.
pub fn of_page(html: &[u8], base: &Url) -> Option<Url> {
    let html = String::from_utf8_lossy(html);
    let marks = html.split('<').skip(1).filter_map(|it| {
        let mark = it.split_once('>')?.0.trim_end_matches('/');
        let is_link = mark.get(..5)?.eq_ignore_ascii_case("link ");
        is_link.then_some(mark)
    });
    let mut links = marks.map(|mark| BytesStart::from_content(mark, "link".len()));
    links.find_map(|link| {
        let kind = attribute(&link, "type")?;
        let is_feed = kind.eq_ignore_ascii_case("application/rss+xml");
        is_feed.then(|| address(&link, "href", base)).flatten()
    })
}

/// The chapters of an episode, from the document that [tells them](Episode::chapters).
pub fn chapters(json: &[u8]) -> serde_json::Result<Vec<Mark>> {
    #[derive(Deserialize)]
    struct Told {
        chapters: Vec<Chapter>,
    }

    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Chapter {
        start_time: f64,
        title: Option<String>,
        /// Whether the listener sees it.
        toc: Option<bool>,
    }

    let told: Told = serde_json::from_slice(json)?;
    let seen = told.chapters.into_iter().filter(|it| it.toc != Some(false));
    let mut marks: Vec<_> = seen
        .filter_map(|it| {
            Some(Mark {
                title: it.title.as_deref().and_then(some),
                start: Duration::try_from_secs_f64(it.start_time).ok()?,
            })
        })
        .collect();
    marks.sort_by_key(|mark| mark.start);
    Ok(marks)
}

fn attribute(tag: &BytesStart<'_>, name: &str) -> Option<String> {
    let mut all = tag.attributes();
    let mut all = all.with_checks(false).flatten();
    let found = all.find(|it| it.key.as_ref() == name)?;
    let value = found.normalized_value(XmlVersion::Implicit1_0).ok()?;
    some(&value)
}

fn address(tag: &BytesStart<'_>, name: &str, base: &Url) -> Option<Url> {
    within_reach(base, &attribute(tag, name)?)
}

/// Where a feed read at `base` says that something is, if it can be asked for there.
fn within_reach(base: &Url, said: &str) -> Option<Url> {
    let url = base.join(&some(said)?).ok()?;
    matches!(url.scheme(), "http" | "https").then_some(url)
}

/// A chapter as Podlove writes it.
fn mark(tag: &BytesStart<'_>) -> Option<Mark> {
    Some(Mark {
        start: length(&attribute(tag, "start")?)?,
        title: attribute(tag, "title"),
    })
}

/// In seconds, or as `1:02:03`.
fn length(said: &str) -> Option<Duration> {
    let parts = said.trim().split(':');
    let seconds = parts.map(str::parse::<f64>).try_fold(0.0, |before, part| {
        part.map(|part| before * 60.0 + part).ok()
    })?;
    Duration::try_from_secs_f64(seconds).ok()
}

fn date(said: &str) -> Option<Timestamp> {
    let parser = rfc2822::DateTimeParser::new().relaxed_weekday(true);
    let written = parser.parse_timestamp(said);
    written.or_else(|_| said.parse()).ok()
}

fn some(said: &str) -> Option<String> {
    let said = said.trim();
    (!said.is_empty()).then(|| said.to_owned())
}

/// What a text says without the marks of HTML, a line for each paragraph.
fn plain(html: &str) -> String {
    let mut text = String::new();
    let mut left = html;
    while let Some((before, after)) = left.split_once('<') {
        text.push_str(before);
        let is_mark = after.starts_with(|it: char| it.is_ascii_alphabetic() || "/!".contains(it));
        let Some((mark, after)) = after.split_once('>').filter(|_| is_mark) else {
            text.push('<');
            left = after;
            continue;
        };
        let name = mark.trim_start_matches('/');
        let name = name.split(|it: char| !it.is_ascii_alphanumeric()).next();
        let name = name.unwrap_or_default().to_ascii_lowercase();
        if BREAKS.contains(&&*name) {
            text.push('\n');
        }
        left = after;
    }
    text.push_str(left);
    let text = characters(&text);
    let lines = text.lines().map(|line| {
        let words: Vec<_> = line.split_whitespace().collect();
        words.join(" ")
    });
    let lines: Vec<_> = lines.filter(|line| !line.is_empty()).collect();
    lines.join("\n")
}

/// The same with the characters that such as `&eacute;` stand for.
fn characters(text: &str) -> String {
    let mut whole = String::new();
    let mut left = text;
    while let Some((before, after)) = left.split_once('&') {
        whole.push_str(before);
        let entity = after.split_once(';').and_then(|(entity, after)| {
            let character = unescape(&format!("&{entity};")).ok()?.into_owned();
            Some((character, after))
        });
        let (character, after) = entity.unwrap_or_else(|| ("&".to_owned(), after));
        whole.push_str(&character);
        left = after;
    }
    whole.push_str(left);
    whole
}

#[cfg(test)]
mod tests {
    use super::*;

    const FEED: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
        <rss version="2.0" xmlns:itunes="http://www.itunes.com/dtds/podcast-1.0.dtd">
          <channel>
            <title>Tides &amp; Reefs</title>
            <itunes:author>Ada Morel</itunes:author>
            <description><![CDATA[<p>The sea,&nbsp;every week.</p><p>With <b>Ada</b>.</p>]]></description>
            <image><url>/small.png</url><title>Another title</title></image>
            <itunes:image href="https://sea.example/cover.jpg"/>
            <itunes:type>serial</itunes:type>
            <item>
              <guid isPermaLink="false">two</guid>
              <title>The storm</title>
              <pubDate>Tue, 10 Mar 2026 06:00:00 +0100</pubDate>
              <itunes:duration>1:02:03</itunes:duration>
              <enclosure url="/two.mp3?a=1&amp;b=2" length="12" type="audio/mpeg"/>
              <description>Nothing shows it</description>
              <psc:chapters xmlns:psc="http://podlove.org/simple-chapters">
                <psc:chapter start="0" title="Wind"/>
                <psc:chapter start="00:10:00.500" title="Rain"/>
              </psc:chapters>
            </item>
            <item>
              <title>The reef</title>
              <enclosure url="https://sea.example/one.mp3" type="audio/mpeg"/>
              <itunes:duration>90</itunes:duration>
              <podcast:chapters url="one.json" type="application/json+chapters"/>
            </item>
            <item><guid>note</guid><title>Nothing to hear</title></item>
            <item><guid>two</guid><title>Again</title><enclosure url="/two.mp3"/></item>
          </channel>
        </rss>"#;

    fn base() -> Result<Url, url::ParseError> {
        Url::parse("https://sea.example/feeds/tides.xml")
    }

    fn mark(title: &str, start: f64) -> Mark {
        Mark {
            title: Some(title.to_owned()),
            start: Duration::from_secs_f64(start),
        }
    }

    #[test]
    fn a_feed_has_what_can_be_heard() -> anyhow::Result<()> {
        let base = base()?;
        let feed = Feed::read(FEED.as_bytes(), &base).unwrap_or_default();
        assert_eq!(feed.title, "Tides & Reefs");
        assert_eq!(feed.author.as_deref(), Some("Ada Morel"));
        assert_eq!(feed.about, "The sea, every week.\nWith Ada.");
        let cover = feed.cover.as_ref().map(Url::as_str);
        assert_eq!(cover, Some("https://sea.example/cover.jpg"));
        assert!(feed.is_serial);
        let storm = Episode {
            id: "two".to_owned(),
            title: "The storm".to_owned(),
            sound: Some(base.join("/two.mp3?a=1&b=2")?),
            published: Some("2026-03-10T05:00:00Z".parse()?),
            length: Duration::from_secs(3723),
            marks: vec![mark("Wind", 0.0), mark("Rain", 600.5)],
            ..Episode::default()
        };
        let sound = base.join("/one.mp3")?;
        let reef = Episode {
            id: sound.to_string(),
            title: "The reef".to_owned(),
            sound: Some(sound),
            length: Duration::from_secs(90),
            chapters: Some(base.join("one.json")?),
            ..Episode::default()
        };
        assert_eq!(feed.episodes, [storm, reef]);
        Ok(())
    }

    #[test]
    fn a_feed_says_how_it_is_written() -> anyhow::Result<()> {
        let xml = b"<?xml version='1.0' encoding = 'ISO-8859-1'?>
            <rss><channel><title>\xc9t\xe9</title><image><url></url></image></channel></rss>";
        let feed = Feed::read(xml, &base()?).unwrap_or_default();
        assert_eq!(feed.title, "Été");
        // The address of the feed is no picture.
        assert_eq!(feed.cover, None);
        let odd = "<?xml encoding=“é?><rss><channel><title>Été</title></channel></rss>";
        let feed = Feed::read(odd.as_bytes(), &base()?).unwrap_or_default();
        assert_eq!(feed.title, "Été");
        Ok(())
    }

    #[test]
    fn a_page_is_no_feed() -> anyhow::Result<()> {
        let base = base()?;
        for page in ["<html><body>Hello</body></html>", "Hello", "", "<rss>"] {
            assert_eq!(Feed::read(page.as_bytes(), &base), None);
        }
        Ok(())
    }

    #[test]
    fn a_page_leads_to_a_feed() -> anyhow::Result<()> {
        let page = br#"<!DOCTYPE html><html><head><meta charset=utf-8>
            <link rel="stylesheet" href="/look.css">
            <LINK rel="alternate" type="application/rss+xml" title="Tides" href="/tides.xml">
            </head><body>Hello</body></html>"#;
        let base = base()?;
        assert_eq!(of_page(page, &base), Some(base.join("/tides.xml")?));
        assert_eq!(of_page(b"<html><link <p>", &base), None);
        Ok(())
    }

    #[test]
    fn a_text_keeps_what_looks_like_a_mark() {
        assert_eq!(
            plain("1 < 2 & 3 > 2<br/>R&D &eacute;t&eacute;"),
            "1 < 2 & 3 > 2\nR&D été"
        );
    }

    #[test]
    fn the_chapters_that_are_only_pictures_are_left_out() -> anyhow::Result<()> {
        let json = br#"{ "version": "1.2.0", "chapters": [
            { "startTime": 60.5, "title": "Rain" },
            { "startTime": 0, "title": "Wind" },
            { "startTime": 30, "img": "https://sea.example/a.png", "toc": false }
        ] }"#;
        assert_eq!(chapters(json)?, [mark("Wind", 0.0), mark("Rain", 60.5)]);
        Ok(())
    }
}
