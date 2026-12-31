//! A book that one listens to: its chapters, whatever files they are in, and where the
//! listener is.

use std::time::Duration;

use jiff::Timestamp;
use serde::{Deserialize, Serialize};

/// How far before the place where one stopped the book goes on, to find its thread
/// again.
const RECALL: Duration = Duration::from_secs(5);
/// A place this near the end of a book is its end: its last words are credits.
const CREDITS: Duration = Duration::from_secs(30);

/// Where the listener is in a book.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Place {
    /// The identifier of the file.
    pub file: String,
    /// In the file.
    pub at: Duration,
    pub is_finished: bool,
    pub heard: Timestamp,
}

/// What is remembered of a book that was listened to.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Bookmark {
    pub place: Place,
    /// One being as it was recorded.
    pub speed: f64,
}

/// Those that the listener is offered.
pub const SPEEDS: [f64; 6] = [0.75, 1.0, 1.25, 1.5, 1.75, 2.0];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Chapter {
    /// `None` when nothing names it: it is then told by its number.
    pub title: Option<String>,
    /// The place of its file among those of the book.
    pub file: usize,
    /// In its file.
    pub start: Duration,
    pub length: Duration,
}

/// Where a chapter starts, as a file marks it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Mark {
    pub title: Option<String>,
    pub start: Duration,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct File {
    pub id: String,
    pub title: String,
    pub length: Duration,
    /// In order.
    pub marks: Vec<Mark>,
}

impl File {
    /// Its chapters, when it is in this place among the files of its book. It is one by
    /// itself unless it marks several.
    fn chapters(&self, file: usize) -> Vec<Chapter> {
        if self.marks.len() < 2 {
            return vec![Chapter {
                title: Some(self.title.clone()),
                file,
                start: Duration::ZERO,
                length: self.length,
            }];
        }
        let nexts = self.marks.iter().skip(1).map(|mark| mark.start);
        // What comes before the first mark is heard with it.
        let starts = std::iter::once(Duration::ZERO).chain(nexts.clone());
        let ends = nexts.chain([self.length]);
        self.marks
            .iter()
            .zip(starts.zip(ends))
            .map(|(mark, (start, end))| Chapter {
                title: mark.title.clone(),
                file,
                start,
                length: end.saturating_sub(start),
            })
            .collect()
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Book {
    files: Vec<File>,
    /// Where each of them starts in the book.
    starts: Vec<Duration>,
    length: Duration,
    chapters: Vec<Chapter>,
}

impl Book {
    /// `files` are in the order of the book.
    pub fn new(files: Vec<File>) -> Self {
        let mut length = Duration::ZERO;
        let files = files.into_iter().map(|file| {
            let start = length;
            length += file.length;
            (start, file)
        });
        let files = files.collect();
        Self::within(files, length)
    }

    /// Those of its files that are there, each after where it starts in the book, which
    /// has this length with the others.
    pub fn within(files: Vec<(Duration, File)>, length: Duration) -> Self {
        let (starts, files): (_, Vec<_>) = files.into_iter().unzip();
        let chapters = files.iter().enumerate();
        let chapters = chapters.flat_map(|(place, file)| file.chapters(place));
        Self {
            chapters: chapters.collect(),
            files,
            starts,
            length,
        }
    }

    pub fn chapters(&self) -> &[Chapter] {
        &self.chapters
    }

    /// The place of the chapter that this place is in.
    pub fn chapter_of(&self, place: &Place) -> Option<usize> {
        self.chapter_at(self.file(place)?, place.at)
    }

    pub fn files(&self) -> &[File] {
        &self.files
    }

    pub fn length(&self) -> Duration {
        self.length
    }

    /// The place of the chapter that is heard there, among those of the book.
    pub fn chapter_at(&self, file: usize, at: Duration) -> Option<usize> {
        self.chapters
            .iter()
            .rposition(|it| it.file == file && it.start <= at)
    }

    /// The file, and the place in it, this far from another one, in seconds. It never
    /// leaves the book.
    pub fn away_from(&self, file: usize, at: Duration, distance: f64) -> (usize, Duration) {
        if self.files.get(file).is_some_and(|it| at >= it.length) {
            // The file is longer than it was told to be: nobody knows where it ends.
            let to = at.as_secs_f64() + distance;
            return (file, Duration::try_from_secs_f64(to).unwrap_or_default());
        }
        let before = self.starts.get(file).copied().unwrap_or_default();
        let to = (before + at).as_secs_f64() + distance;
        self.near(Duration::try_from_secs_f64(to).unwrap_or_default())
    }

    /// The file, and the place in it, that are heard this far in the book, or right after
    /// when that file is not there.
    fn near(&self, to: Duration) -> (usize, Duration) {
        let last = self.files.len().saturating_sub(1);
        let mut files = self.starts.iter().zip(&self.files).enumerate();
        let found =
            files.find(|(place, (start, file))| to < **start + file.length || *place == last);
        found.map_or((0, Duration::ZERO), |(place, (start, file))| {
            (place, to.saturating_sub(*start).min(file.length))
        })
    }

    /// The place this far in the book, or `None` when its file is not there.
    pub fn place_at(&self, to: Duration, heard: Timestamp) -> Option<Place> {
        let (file, at) = self.near(to);
        let place = self.place(file, at, heard)?;
        let found = self.starts[file] + at;
        (found.abs_diff(to) <= RECALL).then_some(place)
    }

    /// How much of the book comes before this place. `None` when its file is gone.
    pub fn heard(&self, place: &Place) -> Option<Duration> {
        if place.is_finished {
            return Some(self.length());
        }
        let file = self.file(place)?;
        Some(self.starts[file] + place.at.min(self.files[file].length))
    }

    /// Whether it has the same files, whatever is known of them.
    pub fn is_same(&self, other: &Self) -> bool {
        let ids = self.files.iter().map(|file| &file.id);
        ids.eq(other.files.iter().map(|file| &file.id))
    }

    /// The file to go on with, and where in it. The start of the book when it is
    /// finished, or when the file is gone.
    pub fn resume(&self, place: &Place) -> (usize, Duration) {
        self.file(place)
            .filter(|_| !place.is_finished)
            .map_or((0, Duration::ZERO), |file| {
                (file, place.at.saturating_sub(RECALL))
            })
    }

    /// What is kept of a listener who is there.
    pub fn place(&self, file: usize, at: Duration, heard: Timestamp) -> Option<Place> {
        let is_last = file + 1 == self.files.len();
        let it = self.files.get(file)?;
        // A file whose length is not known, or that goes on past it, tells no end.
        let is_near_end =
            !it.length.is_zero() && self.length.abs_diff(self.starts[file] + at) <= CREDITS;
        Some(Place {
            file: it.id.clone(),
            at,
            is_finished: is_last && is_near_end,
            heard,
        })
    }

    /// Whether nothing of it comes after its last file.
    pub fn ends_here(&self) -> bool {
        let last = self.starts.last().zip(self.files.last());
        last.is_some_and(|(start, file)| *start + file.length + RECALL >= self.length)
    }

    fn file(&self, place: &Place) -> Option<usize> {
        self.files.iter().position(|file| file.id == place.file)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn minutes(count: u64) -> Duration {
        Duration::from_secs(count * 60)
    }

    fn file(id: &str, length: Duration, marks: Vec<Mark>) -> File {
        File {
            id: id.into(),
            title: id.to_uppercase(),
            length,
            marks,
        }
    }

    fn mark(title: &str, start: Duration) -> Mark {
        Mark {
            title: Some(title.into()),
            start,
        }
    }

    /// A file with three chapters, then one without marks.
    fn book() -> Book {
        let marks = vec![
            mark("Reef", Duration::from_secs(2)),
            mark("Storm", minutes(10)),
            mark("Calm", minutes(25)),
        ];
        Book::new(vec![
            file("a", minutes(40), marks),
            file("b", minutes(20), vec![]),
        ])
    }

    fn place(file: &str, at: Duration) -> Place {
        Place {
            file: file.into(),
            at,
            is_finished: false,
            heard: Timestamp::UNIX_EPOCH,
        }
    }

    #[test]
    fn the_chapters_follow_each_other_from_file_to_file() {
        let book = book();
        let told: Vec<_> = book
            .chapters()
            .iter()
            .map(|it| (it.title.as_deref(), it.file, it.start, it.length))
            .collect();
        let expected = [
            (Some("Reef"), 0, Duration::ZERO, minutes(10)),
            (Some("Storm"), 0, minutes(10), minutes(15)),
            (Some("Calm"), 0, minutes(25), minutes(15)),
            (Some("B"), 1, Duration::ZERO, minutes(20)),
        ];
        assert_eq!(told, expected);
        assert_eq!(book.length(), minutes(60));
    }

    #[test]
    fn a_place_tells_its_chapter() {
        let book = book();
        assert_eq!(book.chapter_at(0, Duration::ZERO), Some(0));
        assert_eq!(book.chapter_at(0, minutes(10)), Some(1));
        assert_eq!(book.chapter_at(1, minutes(3)), Some(3));
        assert_eq!(book.chapter_at(2, Duration::ZERO), None);
    }

    #[test]
    fn a_step_goes_from_file_to_file_and_stays_in_the_book() {
        let book = book();
        let second = Duration::from_secs(1);
        let near_end = minutes(40) - 10 * second;
        assert_eq!(book.away_from(0, near_end, 30.0), (1, 20 * second));
        assert_eq!(book.away_from(1, 5 * second, -15.0), (0, near_end));
        assert_eq!(book.away_from(0, second, -15.0), (0, Duration::ZERO));
        let end = (1, minutes(20));
        assert_eq!(book.away_from(1, minutes(20) - second, 30.0), end);
    }

    #[test]
    fn a_book_whose_files_are_not_all_there_keeps_its_places() {
        let part = |id| file(id, minutes(20), vec![]);
        let files = vec![(minutes(0), part("a")), (minutes(40), part("c"))];
        let book = Book::within(files, minutes(80));
        let heard = Timestamp::UNIX_EPOCH;
        let place = book.place_at(minutes(45), heard);
        assert_eq!(place, book.place(1, minutes(5), heard));
        assert_eq!(place.and_then(|it| book.heard(&it)), Some(minutes(45)));
        assert_eq!(book.place_at(minutes(30), heard), None);
        // More comes after the last one.
        let end = book.place(1, minutes(20), heard);
        assert!(end.is_some_and(|it| !it.is_finished));
        assert!(!book.ends_here());
    }

    #[test]
    fn a_step_past_the_length_that_was_told_stays_near() {
        let book = book();
        let second = Duration::from_secs(1);
        let at = minutes(70);
        assert_eq!(book.away_from(0, at, 30.0), (0, at + 30 * second));
        assert_eq!(book.away_from(1, at, -15.0), (1, at - 15 * second));
        let unknown = Book::new(vec![file("a", Duration::ZERO, vec![])]);
        assert_eq!(unknown.away_from(0, at, 30.0), (0, at + 30 * second));
        assert_eq!(unknown.away_from(0, second, -15.0), (0, Duration::ZERO));
    }

    #[test]
    fn a_book_goes_on_a_little_before_where_it_stopped() {
        let book = book();
        let at = minutes(12);
        assert_eq!(book.resume(&place("b", at)), (1, at - RECALL));
        let start = place("b", Duration::from_secs(1));
        assert_eq!(book.resume(&start), (1, Duration::ZERO));
        assert_eq!(book.heard(&place("b", at)), Some(minutes(52)));
    }

    #[test]
    fn a_book_whose_file_is_gone_starts_over() {
        let gone = place("gone", minutes(12));
        assert_eq!(book().resume(&gone), (0, Duration::ZERO));
        assert_eq!(book().heard(&gone), None);
    }

    #[test]
    fn the_last_words_finish_the_book_and_it_starts_over() {
        let book = book();
        let now = Timestamp::UNIX_EPOCH;
        let end = Duration::from_secs(10);
        let is_finished = |file, at| {
            book.place(file, at, now)
                .is_some_and(|place| place.is_finished)
        };
        assert!(!is_finished(0, minutes(40) - end));
        assert!(!is_finished(1, minutes(12)));
        assert!(is_finished(1, minutes(20) - end));
        assert!(!is_finished(1, minutes(25)));
        let unknown = Book::new(vec![file("a", Duration::ZERO, vec![])]);
        let place = unknown.place(0, end, now);
        assert!(place.is_some_and(|place| !place.is_finished));
        let over = book.place(1, minutes(20) - end, now);
        let over = over.as_ref();
        assert_eq!(over.map(|it| book.resume(it)), Some((0, Duration::ZERO)));
        assert_eq!(over.and_then(|it| book.heard(it)), Some(minutes(60)));
    }
}
