//! The page of what was downloaded: the books of a series are one line, which opens
//! on them.

use hearth_controller::buttons::Button;
use hearth_kit::downloads::Progress;
use hearth_kit::shelf::{Chosen, Entry, Line, Shelf};

use super::{Dialog, Page, State};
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
            Copy::Waiting => Progress::Waiting,
            Copy::WaitingForWifi => Progress::WaitingForWifi,
            Copy::Part(there, pages) => Progress::Copying(there as f64 / pages.max(1) as f64),
            Copy::Whole => Progress::Done,
            Copy::Failed => Progress::Failed,
        })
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
        books.sort_by(|a, b| naming::order(&b.book.series_title, &a.book.series_title));
        let entries = books.iter().zip(0..).map(|(it, order)| Entry {
            id: name(&it.book.key),
            set: Some(name(&it.book.series)),
            order: (0, order),
        });
        self.downloads.shelf.show(entries.collect());
        self.downloads.books = books;
        if self.pages.contains(&Page::Downloads) {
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
        let mut place = 0;
        self.pages.retain(|page| {
            place += 1;
            *page != Page::Downloads || place == 1 || is_series_open
        });
        if is_empty {
            self.pages[0] = Page::Home;
            self.home.open_page();
        }
    }

    pub(super) fn press_downloads(&mut self, button: Button) {
        let shelf = &mut self.downloads.shelf;
        let before = (shelf.place(), shelf.on_action());
        match button {
            Button::Up => shelf.up(),
            Button::Down => shelf.down(),
            Button::Left => shelf.left(),
            Button::Right => shelf.right(),
            Button::Back => return self.leave_page(),
            Button::Confirm => return self.choose_download(),
            _ => {}
        }
        if before != (shelf.place(), shelf.on_action()) {
            return;
        }
        match button {
            Button::Up if self.above() == 0 => self.rise(),
            Button::Down if self.above() == 0 && self.is_upright() => self.go_to_menu(),
            _ => self.nudge(button),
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
                self.pages.push(Page::Downloads);
            }
            None => {}
        }
    }
}
