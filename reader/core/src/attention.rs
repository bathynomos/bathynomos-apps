//! How long the reader is over each book, for the activity.

use std::time::{Duration, Instant};

use bathynomos_kit::activity::{Item, SessionDetails, Spent};
use jiff::Timestamp;

use crate::novel::PAGES;
use crate::shelf::{Book, Key, Progress};

/// Beyond that, pages were jumped over and not turned.
const TURN: usize = 2;

/// After this long on the same page, what comes is another session.
const AWAY: Duration = Duration::from_secs(15 * 60);

/// Longer without turning a page, and the reader is elsewhere.
const PATIENCE: Duration = Duration::from_secs(5 * 60);

/// A time, on the clock that measures and on the one that dates.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Now {
    pub instant: Instant,
    pub date: Timestamp,
}

impl Now {
    pub fn get() -> Self {
        Self {
            instant: Instant::now(),
            date: Timestamp::now(),
        }
    }
}

/// What was spent on a book and not written down yet.
#[derive(Debug, PartialEq)]
pub(crate) struct Read {
    pub item: Item,
    pub spent: Spent,
    pub details: SessionDetails,
}

struct Open {
    key: Key,
    item: Item,
    place: Progress,
    is_novel: bool,
    /// Where the reader was when this was last told.
    told: Progress,
    /// What happened since.
    details: SessionDetails,
    /// Its end was reached, which turning back and forth does not do again.
    has_finished: bool,
    /// Since when the page is over the eyes of the reader; `None` while the
    /// application is not shown.
    since: Option<Instant>,
    spent: Spent,
}

impl Open {
    fn count(&mut self, now: Now) {
        let Some(since) = self.since else {
            return;
        };
        self.since = Some(now.instant);
        let gap = now.instant.saturating_duration_since(since);
        let read = gap.min(PATIENCE);
        // They left after the time that counts, not now.
        self.spent.add(now.date - (gap - read), read);
    }

    fn turn_to(&mut self, place: Progress) {
        if place.finished && !self.place.finished && !self.has_finished {
            self.has_finished = true;
            self.details.finished += 1;
        }
        let turned = place.page.saturating_sub(self.place.page);
        if !self.is_novel && turned <= TURN {
            self.details.pages += turned as u32;
        }
        self.place = place;
    }

    fn take(&mut self) -> Read {
        let mut details = std::mem::take(&mut self.details);
        let told = std::mem::replace(&mut self.told, self.place);
        if self.is_novel {
            details.from = Some(share(&told));
            details.to = Some(share(&self.place));
        }
        Read {
            item: self.item.clone(),
            spent: std::mem::take(&mut self.spent),
            details,
        }
    }
}

/// How far in a novel a place is, from 0 to 1.
fn share(place: &Progress) -> f64 {
    if place.finished {
        1.0
    } else {
        place.page as f64 / (PAGES - 1) as f64
    }
}

/// Whether the reader is somewhere else in the book, whenever that was told.
fn has_moved(from: &Progress, to: &Progress) -> bool {
    (from.page, from.finished, from.spot) != (to.page, to.finished, to.spot)
}

#[derive(Default)]
pub(crate) struct Attention {
    open: Option<Open>,
}

impl Attention {
    /// Follows the book that is read, if any. `item` tells what one that was not
    /// followed is known by. Gives what was spent on the one that was left.
    pub fn follow(
        &mut self,
        book: Option<&Book>,
        item: impl FnOnce(&Book) -> Item,
        now: Now,
    ) -> Option<Read> {
        match (&mut self.open, book) {
            (Some(open), Some(book)) if open.key == book.key => {
                if !has_moved(&open.place, &book.progress) {
                    return None;
                }
                let is_back = open
                    .since
                    .is_some_and(|since| now.instant.saturating_duration_since(since) > AWAY);
                // What was read before is told apart from what comes.
                let before = is_back.then(|| open.take());
                open.count(now);
                open.turn_to(book.progress);
                before
            }
            _ => {
                let left = self.open.take().map(|mut open| {
                    open.count(now);
                    open.take()
                });
                self.open = book.map(|book| Open {
                    key: book.key.clone(),
                    item: item(book),
                    place: book.progress,
                    is_novel: book.is_novel,
                    told: book.progress,
                    details: SessionDetails::default(),
                    has_finished: false,
                    since: Some(now.instant),
                    spent: Spent::default(),
                });
                left
            }
        }
    }

    /// The application is not shown any more: what was spent so far, for what may
    /// be the last time.
    pub fn set_down(&mut self, now: Now) -> Option<Read> {
        let open = self.open.as_mut()?;
        open.count(now);
        open.since = None;
        Some(open.take())
    }

    /// It is shown again.
    pub fn pick_up(&mut self, now: Now) {
        if let Some(open) = &mut self.open {
            open.since = Some(now.instant);
        }
    }
}

#[cfg(test)]
mod tests {
    use bathynomos_kit::activity::{ItemDetails, Kind};

    use super::*;
    use crate::shelf::Progress;

    fn book(id: &str, page: usize, finished: bool) -> Book {
        Book {
            key: Key {
                shelf: 0,
                id: id.to_owned(),
            },
            series: Key {
                shelf: 0,
                id: "series".to_owned(),
            },
            series_title: String::new(),
            name: Default::default(),
            is_novel: false,
            pages: 10,
            progress: Progress {
                page,
                finished,
                at: None,
                spot: None,
            },
            mark: None,
            left_here: None,
            series_read: None,
        }
    }

    fn item(book: &Book) -> Item {
        Item {
            kind: Kind::Book,
            key: book.key.id.clone(),
            title: book.key.id.clone(),
            details: ItemDetails::default(),
        }
    }

    #[test]
    fn the_time_over_a_book_is_told_once_it_is_left() {
        let start = Instant::now();
        let at = |seconds| Now {
            instant: start + Duration::from_secs(seconds),
            date: Timestamp::UNIX_EPOCH + Duration::from_secs(seconds),
        };
        let mut attention = Attention::default();
        let mut follow = |book: Option<Book>, seconds| {
            let spent = attention.follow(book.as_ref(), item, at(seconds));
            spent.map(|it| (it.item.key, it.spent.seconds(), it.details.finished))
        };
        assert_eq!(follow(Some(book("one", 0, false)), 0), None);
        assert_eq!(follow(Some(book("one", 1, false)), 60), None);
        // Away for an hour with the book open.
        let before = Some(("one".to_owned(), 60, 0));
        assert_eq!(follow(Some(book("one", 9, true)), 3660), before);
        // Turning back to look again, and forth, finishes it once.
        assert_eq!(follow(Some(book("one", 8, false)), 3665), None);
        assert_eq!(follow(Some(book("one", 9, true)), 3670), None);
        let left = Some(("one".to_owned(), 300 + 20, 1));
        assert_eq!(follow(Some(book("other", 0, false)), 3680), left);
        assert_eq!(follow(None, 3710), Some(("other".to_owned(), 30, 0)));
        assert_eq!(follow(None, 3720), None);
        // Opening a book that was finished before does not finish it again.
        assert_eq!(follow(Some(book("one", 9, true)), 3730), None);
        assert_eq!(follow(None, 3740), Some(("one".to_owned(), 10, 0)));
    }

    #[test]
    fn nothing_is_counted_while_the_application_is_not_shown() {
        let start = Instant::now();
        let at = |seconds| Now {
            instant: start + Duration::from_secs(seconds),
            date: Timestamp::UNIX_EPOCH + Duration::from_secs(seconds),
        };
        let mut attention = Attention::default();
        let seconds = |read: Option<Read>| read.map(|it| it.spent.seconds());
        attention.follow(Some(&book("one", 0, false)), item, at(0));
        assert_eq!(seconds(attention.set_down(at(20))), Some(20));
        attention.pick_up(at(3600));
        attention.follow(Some(&book("one", 1, false)), item, at(3630));
        assert_eq!(seconds(attention.follow(None, item, at(3640))), Some(40));
    }

    #[test]
    fn a_page_that_moves_while_not_shown_does_not_start_the_clock() {
        let start = Instant::now();
        let at = |seconds| Now {
            instant: start + Duration::from_secs(seconds),
            date: Timestamp::UNIX_EPOCH + Duration::from_secs(seconds),
        };
        let mut attention = Attention::default();
        attention.follow(Some(&book("one", 0, false)), item, at(0));
        attention.set_down(at(20));
        attention.follow(Some(&book("one", 1, false)), item, at(30));
        let left = attention.follow(None, item, at(600));
        assert_eq!(left.map(|it| it.spent.seconds()), Some(0));
    }
    #[test]
    fn pages_that_are_turned_count_and_those_jumped_over_do_not() {
        let start = Instant::now();
        let at = |seconds| Now {
            instant: start + Duration::from_secs(seconds),
            date: Timestamp::UNIX_EPOCH + Duration::from_secs(seconds),
        };
        let mut attention = Attention::default();
        for (seconds, page) in [(0, 0), (10, 2), (20, 8), (30, 9)] {
            attention.follow(Some(&book("one", page, false)), item, at(seconds));
        }
        let left = attention.follow(None, item, at(40));
        assert_eq!(
            left.map(|it| (it.details.pages, it.details.to)),
            Some((3, None))
        );
    }

    #[test]
    fn a_session_of_a_novel_tells_where_it_began_and_ended() {
        let now = Now::get();
        let mut attention = Attention::default();
        let novel = |page| Book {
            is_novel: true,
            pages: PAGES,
            ..book("one", page, false)
        };
        attention.follow(Some(&novel(250)), item, now);
        attention.follow(Some(&novel(500)), item, now);
        let left = attention.follow(None, item, now);
        let span = left.map(|it| (it.details.from, it.details.to, it.details.pages));
        assert_eq!(span, Some((Some(0.25), Some(0.5), 0)));
    }
}
