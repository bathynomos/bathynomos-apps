//! How long the reader is over each book, for the activity.

use std::time::{Duration, Instant};

use bathynomos_kit::activity::Item;

use crate::shelf::{Book, Key};

/// Longer without turning a page, and the reader is elsewhere.
const PATIENCE: Duration = Duration::from_secs(5 * 60);

/// What was spent on a book and not told yet.
#[derive(Debug, PartialEq)]
pub(crate) struct Spent {
    pub item: Item,
    pub seconds: u64,
    pub finished: bool,
}

struct Open {
    key: Key,
    item: Item,
    page: usize,
    /// Whether the book is finished, as it was last seen.
    is_finished: bool,
    /// The reader reached its end since this was last told.
    has_finished: bool,
    since: Instant,
    spent: Duration,
}

impl Open {
    fn count(&mut self, now: Instant) {
        let gap = now.saturating_duration_since(self.since);
        self.spent += gap.min(PATIENCE);
        self.since = now;
    }

    fn take(&mut self) -> Spent {
        let seconds = self.spent.as_secs();
        self.spent -= Duration::from_secs(seconds);
        Spent {
            item: self.item.clone(),
            seconds,
            finished: std::mem::take(&mut self.has_finished),
        }
    }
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
        now: Instant,
    ) -> Option<Spent> {
        match (&mut self.open, book) {
            (Some(open), Some(book)) if open.key == book.key => {
                let finished = book.progress.finished;
                if open.page != book.progress.page || open.is_finished != finished {
                    open.count(now);
                    open.page = book.progress.page;
                    open.has_finished |= finished && !open.is_finished;
                    open.is_finished = finished;
                }
                None
            }
            _ => {
                let left = self.rest(now);
                self.open = book.map(|book| Open {
                    key: book.key.clone(),
                    item: item(book),
                    page: book.progress.page,
                    is_finished: book.progress.finished,
                    has_finished: false,
                    since: now,
                    spent: Duration::ZERO,
                });
                left
            }
        }
    }

    /// What was spent so far, for what may be the last time.
    pub fn rest(&mut self, now: Instant) -> Option<Spent> {
        let open = self.open.as_mut()?;
        open.count(now);
        Some(open.take())
    }
}

#[cfg(test)]
mod tests {
    use bathynomos_kit::activity::Kind;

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
            series: None,
        }
    }

    #[test]
    fn the_time_over_a_book_is_told_once_it_is_left() {
        let start = Instant::now();
        let at = |seconds| start + Duration::from_secs(seconds);
        let mut attention = Attention::default();
        let mut follow = |book: Option<Book>, seconds| {
            let spent = attention.follow(book.as_ref(), item, at(seconds));
            spent.map(|it| (it.item.key, it.seconds, it.finished))
        };
        assert_eq!(follow(Some(book("one", 0, false)), 0), None);
        assert_eq!(follow(Some(book("one", 1, false)), 60), None);
        // Away for an hour with the book open.
        assert_eq!(follow(Some(book("one", 9, true)), 3660), None);
        let left = Some(("one".to_owned(), 60 + 300 + 20, true));
        assert_eq!(follow(Some(book("other", 0, false)), 3680), left);
        assert_eq!(follow(None, 3710), Some(("other".to_owned(), 30, false)));
        assert_eq!(follow(None, 3720), None);
        // Opening a book that was finished before does not finish it again.
        assert_eq!(follow(Some(book("one", 9, true)), 3730), None);
        assert_eq!(follow(None, 3740), Some(("one".to_owned(), 10, false)));
    }
}
