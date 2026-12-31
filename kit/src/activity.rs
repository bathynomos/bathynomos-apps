//! What the user watched, read or heard, day by day, in the format of BathynomOS's
//! ADR 0108. It stays on the device.

use std::io;
use std::path::{Path, PathBuf};

use jiff::civil::DateTime;
use jiff::tz::TimeZone;
use serde::{Deserialize, Serialize};
use tracing::warn;
use uuid::Uuid;

use crate::files;
use crate::worker::Worker;

const DAY: i64 = 24 * 60 * 60;

/// Each day has four parts of six hours, the first from midnight.
const PART: i64 = DAY / 4;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Kind {
    Film,
    Episode,
    Channel,
    Book,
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

    /// Adds the `seconds` spent on `item` until `ended`, as the user's clock shows
    /// it, and whether they finished it then.
    pub fn record(&self, item: Item, ended: DateTime, seconds: u64, finished: bool) {
        if seconds == 0 {
            return;
        }
        let directory = self.directory.clone();
        self.worker.run(move || {
            if let Err(error) = add(&directory, &item, ended, seconds, finished) {
                warn!(%error, "the activity is not kept");
            }
        });
    }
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
        journal.record(film("Draft"), evening, 60, false);
        journal.record(film("Title"), evening, 40, true);
        journal.record(film("Title"), evening, 0, true);
        drop(journal);
        let month = kept(directory.path(), "2026-12.json")?;
        assert_eq!(seen(&month), [(3, 100, true)]);
        assert_eq!(month.items, [film("Title")]);
        Ok(())
    }

    #[test]
    fn a_session_is_cut_at_midnight_between_two_months() -> TestResult {
        let directory = tempfile::tempdir()?;
        let journal = Journal::open(directory.path().to_owned())?;
        let after = date(2027, 1, 1).at(0, 0, 50, 0);
        journal.record(film("Title"), after, 80, true);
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
