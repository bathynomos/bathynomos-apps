//! What the user watched, read or heard, day by day, in the format of BathynomOS's
//! ADR 0108. It stays on the device.

use std::fs;
use std::io::{self, ErrorKind};
use std::mem;
use std::path::{Path, PathBuf};
use std::time::Duration;

use jiff::Timestamp;
use jiff::civil::DateTime;
use jiff::tz::TimeZone;
use serde::{Deserialize, Serialize};
use tracing::warn;
use uuid::Uuid;

use crate::bathynomos;
use crate::files;
use crate::worker::Worker;

/// The file that tells that nothing is to be kept.
const OFF: &str = "off";

const DAY: i64 = 24 * 60 * 60;

/// Each day has four parts of six hours, the first from midnight.
const PART: i64 = DAY / 4;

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
    Song,
}

/// What time was spent on, told so that it outlives its removal.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Item {
    pub kind: Kind,
    #[serde(rename = "item")]
    pub key: String,
    pub title: String,
    /// The series or the album that it belongs to.
    pub series: Option<String>,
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
            _ => self.0.push(Stretch { ended, lasted }),
        }
    }

    /// The whole seconds of it.
    pub fn seconds(&self) -> u64 {
        self.0.iter().map(|it| it.lasted.as_secs()).sum()
    }
}

/// The time spent on an item within one part of one day.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Row {
    kind: Kind,
    item: String,
    /// Days since 1 January 1970.
    day: i64,
    part: i64,
    seconds: i64,
    finished: bool,
}

/// What a file holds: a month, so that what is written again each time stays small.
#[derive(Debug, Default, Serialize, Deserialize)]
struct Month {
    items: Vec<Item>,
    rows: Vec<Row>,
}

impl Month {
    fn add(&mut self, item: &Item, row: Row) {
        let is_item = |it: &&mut Item| it.kind == item.kind && it.key == item.key;
        match self.items.iter_mut().find(is_item) {
            Some(known) => known.clone_from(item),
            None => self.items.push(item.clone()),
        }
        let is_row = |it: &&mut Row| {
            (it.kind, &it.item, it.day, it.part) == (row.kind, &row.item, row.day, row.part)
        };
        match self.rows.iter_mut().find(is_row) {
            Some(known) => {
                known.seconds += row.seconds;
                known.finished |= row.finished;
            }
            None => self.rows.push(row),
        }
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

    /// Writes down what was `spent` on `item`, by the clock of `zone`, and whether
    /// the user finished it at the end of that.
    pub fn record(&self, item: Item, spent: Spent, zone: &TimeZone, finished: bool) {
        if !bathynomos::allows_history() {
            return;
        }
        let count = spent.0.len();
        for (index, stretch) in spent.0.into_iter().enumerate() {
            let seconds = stretch.lasted.as_secs();
            if seconds == 0 {
                continue;
            }
            let ended = stretch.ended.to_zoned(zone.clone()).datetime();
            let finished = finished && index + 1 == count;
            let (directory, item) = (self.directory.clone(), item.clone());
            self.worker.run(move || {
                if directory.join(OFF).exists() {
                    return;
                }
                if let Err(error) = add(&directory, &item, ended, seconds, finished) {
                    warn!(%error, "the activity is not kept");
                }
            });
        }
    }

    /// The same, and `spent` starts again from nothing.
    pub fn take(&self, item: Item, spent: &mut Spent, zone: &TimeZone, finished: bool) {
        self.record(item, mem::take(spent), zone, finished);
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

fn add(
    directory: &Path,
    item: &Item,
    ended: DateTime,
    seconds: u64,
    finished: bool,
) -> io::Result<()> {
    // The seconds that the user's clock would have counted since 1970.
    let ended = ended
        .to_zoned(TimeZone::UTC)
        .map_err(io::Error::other)?
        .timestamp()
        .as_second();
    let mut from = ended.saturating_sub_unsigned(seconds);
    while from < ended {
        let to = ((from.div_euclid(PART) + 1) * PART).min(ended);
        let day = from.div_euclid(DAY);
        let file = directory.join(month(day)?);
        let mut kept: Month = files::read_undamaged(&file)?.unwrap_or_default();
        let row = Row {
            kind: item.kind,
            item: item.key.clone(),
            day,
            part: from.rem_euclid(DAY) / PART,
            seconds: to - from,
            // Finished at the end, not in the parts before.
            finished: finished && to == ended,
        };
        kept.add(item, row);
        files::keep(&file, &kept)?;
        from = to;
    }
    Ok(())
}

/// The name of the file that holds a day.
fn month(day: i64) -> io::Result<String> {
    let midnight = jiff::Timestamp::from_second(day * DAY).map_err(io::Error::other)?;
    let date = midnight.to_zoned(TimeZone::UTC).date();
    Ok(format!("{:04}-{:02}.json", date.year(), date.month()))
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;

    use super::*;

    type TestResult = Result<(), Box<dyn std::error::Error>>;

    fn film(title: &str) -> Item {
        Item {
            kind: Kind::Film,
            key: Item::key(&["server", "one"]),
            title: title.to_owned(),
            series: None,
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

    fn seen(month: &Month) -> Vec<(i64, i64, bool)> {
        let rows = month.rows.iter();
        rows.map(|row| (row.part, row.seconds, row.finished))
            .collect()
    }

    #[test]
    fn time_adds_up_in_its_part_of_the_day() -> TestResult {
        let directory = tempfile::tempdir()?;
        let journal = Journal::open(directory.path().to_owned())?;
        let evening = date(2026, 12, 31).at(20, 0, 0, 0);
        journal.record(
            film("Draft"),
            spent(&[(evening, 60)])?,
            &TimeZone::UTC,
            false,
        );
        journal.record(
            film("Title"),
            spent(&[(evening, 40)])?,
            &TimeZone::UTC,
            true,
        );
        journal.record(film("Title"), Spent::default(), &TimeZone::UTC, true);
        drop(journal);
        let month = kept(directory.path(), "2026-12.json")?;
        assert_eq!(seen(&month), [(3, 100, true)]);
        assert_eq!(month.items, [film("Title")]);
        Ok(())
    }

    #[test]
    fn time_is_kept_at_the_hour_when_it_was_spent() -> TestResult {
        let directory = tempfile::tempdir()?;
        let journal = Journal::open(directory.path().to_owned())?;
        let at = |hour, minute| date(2026, 12, 31).at(hour, minute, 0, 0);
        // A film paused in the morning, and seen to its end in the evening.
        let spent = spent(&[(at(8, 0), 600), (at(20, 0), 30), (at(20, 1), 30)])?;
        journal.record(film("Title"), spent, &TimeZone::UTC, true);
        drop(journal);
        let month = kept(directory.path(), "2026-12.json")?;
        assert_eq!(seen(&month), [(1, 600, false), (3, 60, true)]);
        Ok(())
    }

    #[test]
    fn nothing_is_kept_once_the_user_says_so_and_all_can_be_erased() -> TestResult {
        let directory = tempfile::tempdir()?;
        let journal = Journal::open(directory.path().join("activity"))?;
        let at = |hour| date(2026, 12, 31).at(hour, 0, 0, 0);
        let watch = |hour| -> TestResult {
            let spent = spent(&[(at(hour), 60)])?;
            journal.record(film("Title"), spent, &TimeZone::UTC, false);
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
        assert_eq!(seen(&kept(&kept_in, "2026-12.json")?), [(3, 60, false)]);
        assert!(!Journal::open(kept_in)?.is_kept());
        Ok(())
    }

    #[test]
    fn a_session_is_cut_at_midnight_between_two_months() -> TestResult {
        let directory = tempfile::tempdir()?;
        let journal = Journal::open(directory.path().to_owned())?;
        let after = date(2027, 1, 1).at(0, 0, 50, 0);
        journal.record(film("Title"), spent(&[(after, 80)])?, &TimeZone::UTC, true);
        drop(journal);
        assert_eq!(
            seen(&kept(directory.path(), "2026-12.json")?),
            [(3, 30, false)]
        );
        assert_eq!(
            seen(&kept(directory.path(), "2027-01.json")?),
            [(0, 50, true)]
        );
        Ok(())
    }
}
