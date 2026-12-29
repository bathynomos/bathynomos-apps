//! The page of what was downloaded: the books of a series are one line, which opens
//! on them.

use bathynomos_controller::buttons::Button;
use bathynomos_kit::downloads::Progress;
use bathynomos_kit::shelf::{Chosen, Entry, Line, Shelf};

use super::{Dialog, Order, Page, State, is_awaited};
use crate::copies::{Copy, Downloaded};
use crate::naming;
use crate::shelf::{Book, Key};

#[derive(Debug, Default)]
pub struct Downloads {
    shelf: Shelf,
    /// Those of the shelf, in its order.
    books: Vec<Downloaded>,
}

/// What tells a book or a series from all the others.
fn name(key: &Key) -> String {
    format!("{} {}", key.shelf, key.id)
}

impl Downloads {
    pub fn shelf(&self) -> &Shelf {
        &self.shelf
    }

    pub fn books(&self) -> &[Downloaded] {
        &self.books
    }

    /// The title of the series whose books are listed.
    pub fn open_series(&self) -> Option<&str> {
        let open = self.shelf.open_set()?;
        let mut books = self.books.iter().map(|it| &it.book);
        let one = books.find(|book| name(&book.series) == open)?;
        Some(&one.series_title)
    }

    /// The books of a line.
    pub fn of(&self, line: &Line) -> Vec<&Downloaded> {
        match line {
            Line::One(place) => vec![&self.books[*place]],
            Line::Set(places) => places.iter().map(|&it| &self.books[it]).collect(),
        }
    }

    /// The book that has the focus.
    pub(super) fn book(&self) -> Option<&Book> {
        match self.shelf.lines().get(self.shelf.place())? {
            Line::One(place) => Some(&self.books[*place].book),
            Line::Set(_) => None,
        }
    }

    pub(super) fn close_series(&mut self) {
        self.shelf.back();
    }

    pub(super) fn point(&mut self, place: usize, on_action: bool) -> bool {
        self.shelf.point(place, on_action)
    }
}

impl State {
    pub fn downloads(&self) -> &Downloads {
        &self.downloads
    }

    /// What the device has left for them, in bytes.
    pub fn free_space(&self) -> u64 {
        let copied = self.home.copied.values().map(|it| it.free);
        copied.max().unwrap_or_default()
    }

    /// How far the copy of a book is, for its line.
    pub fn progress(&self, book: &Key) -> Option<Progress> {
        let copied = self.home.copied.get(&book.shelf)?;
        Some(match self.copy(book)? {
            Copy::Waiting if copied.lacks_room => Progress::NoRoom,
            Copy::Waiting | Copy::Paused(..) => Progress::Waiting,
            Copy::WaitingForWifi => Progress::WaitingForWifi,
            Copy::Part(there, pages) => Progress::Copying(there as f64 / pages.max(1) as f64),
            Copy::Whole => Progress::Done,
            Copy::Failed => Progress::Failed,
        })
    }

    /// The books that are not whole yet, in the order in which each server copies its
    /// own.
    pub fn queue(&self) -> Vec<&Downloaded> {
        let servers = self.home.copied.values();
        let books = servers.flat_map(|copied| {
            let queue = copied.queue.iter();
            queue.filter_map(|key| copied.books.iter().find(|it| it.book.key == *key))
        });
        let is_left = |book: &&Downloaded| self.copy(&book.book.key).is_some_and(is_awaited);
        books.filter(is_left).collect()
    }

    /// Has these books wait until the reader says otherwise, or go on.
    pub fn pause(&mut self, books: &[Key], is_paused: bool) {
        for (shelf, copied) in &mut self.home.copied {
            let mut changed = Vec::new();
            for book in books {
                let Some(copy) = copied.states.get_mut(book) else {
                    continue;
                };
                *copy = match *copy {
                    Copy::Part(there, pages) if is_paused => Copy::Paused(there, pages),
                    Copy::Waiting | Copy::WaitingForWifi if is_paused => Copy::Paused(0, 0),
                    Copy::Paused(..) if !is_paused => Copy::Waiting,
                    _ => continue,
                };
                changed.push(book.clone());
            }
            if !changed.is_empty() {
                self.orders.push(Order::Pause(*shelf, changed, is_paused));
            }
        }
        self.change_books();
    }

    /// Copies a book before the one that comes before it.
    pub fn move_up(&mut self, book: &Key) {
        self.move_to(book, |place| place.saturating_sub(1));
    }

    /// Copies a book before all the others of its server.
    pub fn put_first(&mut self, book: &Key) {
        self.move_to(book, |_| 0);
    }

    fn move_to(&mut self, book: &Key, to: impl Fn(usize) -> usize) {
        let Some(copied) = self.home.copied.get_mut(&book.shelf) else {
            return;
        };
        let states = &copied.states;
        let is_left = |book: &Key| states.get(book).copied().is_some_and(is_awaited);
        copied.queue.retain(is_left);
        let place = copied.queue.iter().position(|it| it == book);
        if let Some(place) = place.filter(|place| to(*place) != *place) {
            copied.queue[to(place)..=place].rotate_right(1);
            let queue = copied.queue.clone();
            self.orders.push(Order::Arrange(book.shelf, queue));
            self.change_books();
        }
    }

    /// Opens the page of the series of a download, which tells more of it and removes
    /// it.
    pub fn open_series_of_download(&mut self, book: &Key) {
        let mut books = self.downloads.books.iter().map(|it| &it.book);
        if let Some(book) = books.find(|it| it.key == *book).cloned() {
            self.open_series_of(&book);
        }
    }

    /// Gives up a book that is not whole yet.
    pub fn give_up(&mut self, book: &Key) {
        let queue = self.queue().into_iter();
        let mut series = queue.filter(|it| it.book.key == *book);
        if let Some(series) = series.next().map(|it| it.book.series.clone()) {
            self.uncopy(series, vec![book.clone()]);
        }
    }

    /// Lists the downloads as they now are, the series in alphabetical order.
    pub(super) fn arrange_downloads(&mut self) {
        let before = self.downloads.book().map(|book| book.key.clone());
        let copied = self.home.copied.values().flat_map(|it| &it.books);
        let mut books: Vec<Downloaded> = copied
            .filter(|it| self.copy(&it.book.key).is_some())
            .cloned()
            .collect();
        // The shelf starts with the last.
        books.sort_by(|a, b| naming::title_order(&b.book.series_title, &a.book.series_title));
        let entries = books.iter().zip(0..).map(|(it, order)| Entry {
            id: name(&it.book.key),
            set: Some(name(&it.book.series)),
            order: (0, order),
        });
        self.downloads.shelf.show(entries.collect());
        self.downloads.books = books;
        if self.root() == Page::Downloads {
            if self.page() == Page::Downloads
                && self.downloads.book().map(|book| &book.key) != before.as_ref()
            {
                self.dialog.take_if(|(dialog, _)| dialog.is_about_book());
            }
            self.leave_downloads_that_are_gone();
        }
    }

    fn leave_downloads_that_are_gone(&mut self) {
        let is_empty = self.downloads.shelf.is_empty();
        let is_series_open = self.downloads.shelf.open_set().is_some();
        self.over
            .retain(|page| *page != Page::Downloads || is_series_open);
        if is_empty {
            self.home.open_page();
        }
    }

    pub(super) fn press_downloads(&mut self, button: Button) {
        let shelf = &mut self.downloads.shelf;
        match button {
            Button::Confirm => self.choose_download(),
            _ if shelf.press(button) => {}
            _ => self.leave_page(button),
        }
    }

    /// Opens a book. The page of its series tells more of one that is not there.
    fn choose_download(&mut self) {
        match self.downloads.shelf.confirm() {
            Some(Chosen::Open(place)) => {
                let book = self.downloads.books[place].book.clone();
                if self.copy(&book.key) == Some(Copy::Whole) {
                    self.open_in_series(book);
                } else {
                    self.open_series_of(&book);
                }
            }
            Some(Chosen::Discard(place)) => {
                let book = &self.downloads.books[place].book;
                let (series, book) = (book.series.clone(), book.key.clone());
                if self.copy(&book) == Some(Copy::Whole) {
                    self.ask(Dialog::Removal { of_series: false });
                } else {
                    self.uncopy(series, vec![book]);
                }
            }
            None if self.above() == 0 && self.downloads.shelf.open_set().is_some() => {
                self.over.push(Page::Downloads);
            }
            None => {}
        }
    }
}
