//! What the user watched, read or heard, session by session, in the format of
//! BathynomOS's ADR 0109. It stays on the device.

use std::fs;
use std::io::{self, ErrorKind};
use std::mem;
use std::path::{Path, PathBuf};
use std::time::Duration;

use jiff::Timestamp;
use jiff::tz::TimeZone;
use serde::{Deserialize, Serialize};
use tracing::warn;
use uuid::Uuid;

use crate::bathynomos;
use crate::files;
use crate::worker::Worker;

/// The file that tells that nothing is to be kept.
const OFF: &str = "off";

/// A stretch that starts this soon after the last one of the same item goes on with
/// its session.
const SAME_SESSION: i64 = 15 * 60;

/// A shorter break than this does not end a stretch.
const BREAK: Duration = Duration::from_secs(60);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Kind {
    Film,
    Episode,
    Channel,
    Book,
    Audiobook,
    /// An episode of one, whose title is the series.
    Podcast,
    Song,
}

/// What time was spent on, told so that it outlives its removal.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Item {
    pub kind: Kind,
    pub key: String,
    pub title: String,
    pub details: ItemDetails,
}

/// What is known of an item. What is not is left out.
#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ItemDetails {
    /// The series or the album that it belongs to.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub series: Option<String>,
    /// Those who sing a song or wrote a book.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub makers: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub genres: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub year: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub season: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub episode: Option<u32>,
    /// How long it lasts, in seconds.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub length: Option<u64>,
    /// How many it has.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pages: Option<usize>,
}

impl ItemDetails {
    /// Not every way to an item tells all of it: what `newer` does not know stays.
    fn learn(&mut self, newer: Self) {
        fn known<T>(old: &mut Option<T>, new: Option<T>) {
            if new.is_some() {
                *old = new;
            }
        }
        fn listed(old: &mut Vec<String>, new: Vec<String>) {
            if !new.is_empty() {
                *old = new;
            }
        }
        known(&mut self.series, newer.series);
        listed(&mut self.makers, newer.makers);
        listed(&mut self.genres, newer.genres);
        known(&mut self.year, newer.year);
        known(&mut self.season, newer.season);
        known(&mut self.episode, newer.episode);
        known(&mut self.length, newer.length);
        known(&mut self.pages, newer.pages);
    }
}

/// What happened during a session, besides the time.
#[derive(Debug, Default, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SessionDetails {
    /// How many times the item was finished.
    #[serde(skip_serializing_if = "is_none_of")]
    pub finished: u32,
    #[serde(skip_serializing_if = "is_none_of")]
    pub pages: u32,
    /// How many times it was started.
    #[serde(skip_serializing_if = "is_none_of")]
    pub plays: u32,
    /// How many times it was left for another before it counted.
    #[serde(skip_serializing_if = "is_none_of")]
    pub skipped: u32,
    /// Where in a book the session began and ended, from 0 to 1.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub from: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub to: Option<f64>,
}

fn is_none_of(count: &u32) -> bool {
    *count == 0
}

impl SessionDetails {
    fn counts_something(&self) -> bool {
        self.finished + self.pages + self.plays + self.skipped > 0
    }

    /// Adds what happened next.
    pub fn follow(&mut self, next: Self) {
        self.finished += next.finished;
        self.pages += next.pages;
        self.plays += next.plays;
        self.skipped += next.skipped;
        self.from = self.from.or(next.from);
        self.to = next.to.or(self.to);
    }
}

impl Item {
    /// The key of what `parts` tell from the rest, such as a server and its own name
    /// for it. It is the same from one run to the next, and gives none of them away,
    /// for an address can hold a password.
    pub fn key(parts: &[&str]) -> String {
        Uuid::new_v5(&Uuid::NAMESPACE_OID, parts.join("\n").as_bytes()).to_string()
    }
}

/// Time spent on something and not written down yet, with when it was.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Spent(Vec<Stretch>);

#[derive(Debug, Clone, Copy, PartialEq)]
struct Stretch {
    started: Timestamp,
    ended: Timestamp,
    lasted: Duration,
}

impl Spent {
    /// Adds the time that `lasted` until `ended`.
    pub fn add(&mut self, ended: Timestamp, lasted: Duration) {
        if lasted.is_zero() {
            return;
        }
        let since_last = |last: &Stretch| ended.duration_since(last.ended).unsigned_abs();
        match self.0.last_mut() {
            Some(last) if since_last(last) <= lasted + BREAK => {
                last.ended = ended;
                last.lasted += lasted;
            }
            _ => self.0.push(Stretch {
                started: ended - lasted,
                ended,
                lasted,
            }),
        }
    }

    /// The whole seconds of it.
    pub fn seconds(&self) -> u64 {
        self.0.iter().map(|it| it.lasted.as_secs()).sum()
    }
}

/// A time over an item, from its start to its end.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Session {
    kind: Kind,
    key: String,
    /// Seconds since 1970, UTC, as `ended`.
    started: i64,
    ended: i64,
    /// Those that were spent on it, without the pauses.
    seconds: u64,
    /// By how many seconds the user's clock was ahead of UTC at the start.
    ahead: i32,
    details: SessionDetails,
}

/// What a file holds: a month, so that what is written again each time stays small.
#[derive(Debug, Default, Serialize, Deserialize)]
struct Month {
    items: Vec<Item>,
    sessions: Vec<Session>,
}

impl Month {
    fn describe(&mut self, item: &Item) {
        let is_item = |it: &&mut Item| it.kind == item.kind && it.key == item.key;
        match self.items.iter_mut().find(is_item) {
            Some(known) => {
                known.title.clone_from(&item.title);
                known.details.learn(item.details.clone());
            }
            None => self.items.push(item.clone()),
        }
    }

    /// The session that `next` goes on with, if any.
    fn gone_on_by(&mut self, next: &Session) -> Option<&mut Session> {
        let same = |it: &&mut Session| (it.kind, &it.key) == (next.kind, &next.key);
        let last = self.sessions.iter_mut().rev().find(same);
        // Far before it too, the clock was set back.
        last.filter(|last| next.started.abs_diff(last.ended) <= SAME_SESSION.unsigned_abs())
    }
}

/// Where the activity is kept, written on a thread of its own.
pub struct Journal {
    directory: PathBuf,
    worker: Worker,
}

impl Journal {
    pub fn open(directory: PathBuf) -> io::Result<Self> {
        Ok(Self {
            directory,
            worker: Worker::new("activity")?,
        })
    }

    /// Whether the user has it kept, which they do until they say otherwise.
    pub fn is_kept(&self) -> bool {
        !self.directory.join(OFF).exists()
    }

    pub fn set_kept(&self, is_kept: bool) {
        let directory = self.directory.clone();
        self.worker.run(move || {
            let off = directory.join(OFF);
            let done = if is_kept {
                fs::remove_file(off)
            } else {
                fs::create_dir_all(&directory).and_then(|()| fs::write(off, []))
            };
            if let Err(error) = done
                && error.kind() != ErrorKind::NotFound
            {
                warn!(%error, "the choice about the history is not kept");
            }
        });
    }

    /// Removes all that was kept.
    pub fn erase(&self) {
        let directory = self.directory.clone();
        self.worker.run(move || {
            if let Err(error) = erase(&directory) {
                warn!(%error, "the history is not erased");
            }
        });
    }

    /// Writes down what was `spent` on `item`, by the clock of `zone`, and what
    /// happened meanwhile.
    pub fn record(&self, item: Item, spent: Spent, zone: &TimeZone, details: SessionDetails) {
        if !bathynomos::allows_history() {
            return;
        }
        let mut stretches = spent.0;
        // A song can be left before any of its time is told.
        if stretches.is_empty() && details.counts_something() {
            let now = Timestamp::now();
            stretches.push(Stretch {
                started: now,
                ended: now,
                lasted: Duration::ZERO,
            });
        }
        let count = stretches.len();
        for (index, stretch) in stretches.into_iter().enumerate() {
            // What happened is told with the last of the time.
            let details = if index + 1 == count {
                details
            } else {
                SessionDetails::default()
            };
            let seconds = stretch.lasted.as_secs();
            if seconds == 0 && !details.counts_something() {
                continue;
            }
            let session = Session {
                kind: item.kind,
                key: item.key.clone(),
                started: stretch.started.as_second(),
                ended: stretch.ended.as_second(),
                seconds,
                ahead: zone.to_offset(stretch.started).seconds(),
                details,
            };
            let (directory, item) = (self.directory.clone(), item.clone());
            self.worker.run(move || {
                if directory.join(OFF).exists() {
                    return;
                }
                if let Err(error) = add(&directory, &item, session) {
                    warn!(%error, "the activity is not kept");
                }
            });
        }
    }

    /// The same, and `spent` starts again from nothing.
    pub fn take(&self, item: Item, spent: &mut Spent, zone: &TimeZone, details: SessionDetails) {
        self.record(item, mem::take(spent), zone, details);
    }
}

/// The months, and those that were set aside as damaged.
fn erase(directory: &Path) -> io::Result<()> {
    let entries = match fs::read_dir(directory) {
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(()),
        entries => entries?,
    };
    for entry in entries {
        let file = entry?.path();
        if file.file_name() != Some(OFF.as_ref()) {
            fs::remove_file(file)?;
        }
    }
    Ok(())
}

/// A session is in the file of the month of its start on the user's clock, and
/// stays there when it goes on into the next one.
fn add(directory: &Path, item: &Item, session: Session) -> io::Result<()> {
    let start = session.started + i64::from(session.ahead);
    // What goes on since the month before is still in its file.
    for at in [start, last_of_month_before(start)?] {
        let file = directory.join(month(at)?);
        let Some(mut kept) = files::read_undamaged::<Month>(&file)? else {
            continue;
        };
        if let Some(last) = kept.gone_on_by(&session) {
            last.ended = last.ended.max(session.ended);
            last.seconds += session.seconds;
            last.details.follow(session.details);
            kept.describe(item);
            return files::keep(&file, &kept);
        }
    }
    let file = directory.join(month(start)?);
    let mut kept: Month = files::read_undamaged(&file)?.unwrap_or_default();
    kept.describe(item);
    kept.sessions.push(session);
    files::keep(&file, &kept)
}

fn last_of_month_before(second: i64) -> io::Result<i64> {
    let moment = Timestamp::from_second(second).map_err(io::Error::other)?;
    let first = moment.to_zoned(TimeZone::UTC).date().first_of_month();
    let midnight = first.to_zoned(TimeZone::UTC).map_err(io::Error::other)?;
    Ok(midnight.timestamp().as_second() - 1)
}

/// The name of the file that holds what starts at `second` of the user's clock.
fn month(second: i64) -> io::Result<String> {
    let moment = Timestamp::from_second(second).map_err(io::Error::other)?;
    let date = moment.to_zoned(TimeZone::UTC).date();
    Ok(format!("{:04}-{:02}.json", date.year(), date.month()))
}

#[cfg(test)]
mod tests {
    use jiff::civil::{DateTime, date};

    use super::*;

    type TestResult = Result<(), Box<dyn std::error::Error>>;

    fn film(title: &str) -> Item {
        Item {
            kind: Kind::Film,
            key: Item::key(&["server", "one"]),
            title: title.to_owned(),
            details: ItemDetails::default(),
        }
    }

    fn spent(stretches: &[(DateTime, u64)]) -> Result<Spent, jiff::Error> {
        let mut spent = Spent::default();
        for &(ended, seconds) in stretches {
            let ended = ended.to_zoned(TimeZone::UTC)?.timestamp();
            spent.add(ended, Duration::from_secs(seconds));
        }
        Ok(spent)
    }

    fn kept(directory: &Path, month: &str) -> io::Result<Month> {
        Ok(files::read(&directory.join(month))?.unwrap_or_default())
    }

    /// The seconds of each session, from its start to its end, and how often it
    /// finished the item.
    fn seen(month: &Month) -> Vec<(u64, i64, u32)> {
        let sessions = month.sessions.iter();
        sessions
            .map(|it| (it.seconds, it.ended - it.started, it.details.finished))
            .collect()
    }

    fn finished() -> SessionDetails {
        SessionDetails {
            finished: 1,
            ..SessionDetails::default()
        }
    }

    #[test]
    fn a_session_goes_on_after_a_short_break_and_not_after_a_long_one() -> TestResult {
        let directory = tempfile::tempdir()?;
        let journal = Journal::open(directory.path().to_owned())?;
        let at = |hour, minute| date(2026, 12, 31).at(hour, minute, 0, 0);
        let mut described = film("Draft");
        described.details.year = Some(1999);
        let watch = |item, stretches: &[(DateTime, u64)], details| -> TestResult {
            journal.record(item, spent(stretches)?, &TimeZone::UTC, details);
            Ok(())
        };
        watch(described, &[(at(8, 10), 600)], SessionDetails::default())?;
        watch(film("Title"), &[(at(8, 20), 60)], finished())?;
        watch(film("Title"), &[(at(20, 0), 30)], finished())?;
        drop(journal);
        let month = kept(directory.path(), "2026-12.json")?;
        assert_eq!(seen(&month), [(660, 1200, 1), (30, 30, 1)]);
        assert_eq!(month.items.len(), 1);
        assert_eq!(month.items[0].title, "Title");
        assert_eq!(month.items[0].details.year, Some(1999));
        Ok(())
    }

    #[test]
    fn a_session_stays_in_the_month_where_it_started() -> TestResult {
        let directory = tempfile::tempdir()?;
        let journal = Journal::open(directory.path().to_owned())?;
        let before = date(2026, 12, 31).at(23, 59, 0, 0);
        let after = date(2027, 1, 1).at(0, 5, 0, 0);
        let later = date(2027, 1, 1).at(0, 20, 0, 0);
        for ended in [before, after, later] {
            let spent = spent(&[(ended, 60)])?;
            journal.record(film("Title"), spent, &TimeZone::UTC, finished());
        }
        drop(journal);
        let month = kept(directory.path(), "2026-12.json")?;
        assert_eq!(seen(&month), [(180, 1320, 3)]);
        assert!(!directory.path().join("2027-01.json").exists());
        Ok(())
    }

    #[test]
    fn a_skip_is_kept_even_without_any_time() -> TestResult {
        let directory = tempfile::tempdir()?;
        let journal = Journal::open(directory.path().to_owned())?;
        let skipped = SessionDetails {
            plays: 1,
            skipped: 1,
            ..SessionDetails::default()
        };
        journal.record(film("Title"), Spent::default(), &TimeZone::UTC, skipped);
        drop(journal);
        let kept: Vec<_> = fs::read_dir(directory.path())?.collect();
        assert_eq!(kept.len(), 1);
        Ok(())
    }

    #[test]
    fn a_clock_that_was_set_back_starts_another_session() -> TestResult {
        let directory = tempfile::tempdir()?;
        let journal = Journal::open(directory.path().to_owned())?;
        for day in [20, 10] {
            let spent = spent(&[(date(2026, 12, day).at(20, 0, 0, 0), 60)])?;
            journal.record(film("Title"), spent, &TimeZone::UTC, finished());
        }
        drop(journal);
        let month = kept(directory.path(), "2026-12.json")?;
        assert_eq!(seen(&month), [(60, 60, 1), (60, 60, 1)]);
        Ok(())
    }

    #[test]
    fn nothing_is_kept_once_the_user_says_so_and_all_can_be_erased() -> TestResult {
        let directory = tempfile::tempdir()?;
        let journal = Journal::open(directory.path().join("activity"))?;
        let at = |hour| date(2026, 12, 31).at(hour, 0, 0, 0);
        let watch = |hour| -> TestResult {
            let spent = spent(&[(at(hour), 60)])?;
            journal.record(
                film("Title"),
                spent,
                &TimeZone::UTC,
                SessionDetails::default(),
            );
            Ok(())
        };
        watch(8)?;
        journal.set_kept(false);
        watch(14)?;
        journal.erase();
        journal.set_kept(true);
        watch(20)?;
        journal.set_kept(false);
        drop(journal);
        let kept_in = directory.path().join("activity");
        assert_eq!(seen(&kept(&kept_in, "2026-12.json")?), [(60, 60, 0)]);
        assert!(!Journal::open(kept_in)?.is_kept());
        Ok(())
    }
}
