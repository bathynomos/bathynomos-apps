//! The home screen: what the shelves brought, by rows, and where the focus is.

use std::collections::HashMap;
use std::ops::Range;

use hearth_kit::rows::{self, Rows};

use super::{DRIVES, HomeRows, Request};
use crate::copies::Copied;
use crate::naming;
use crate::server;
use crate::shelf::{self, Book, Category, Details, Key, Part, Series, ShelfId};

/// Where they are among the entries of the menu.
const SEARCH: usize = 1;
const HOME: usize = 2;

/// An entry of the menu, in their order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Top {
    Settings,
    Search,
    /// The rows of this screen.
    Home,
    /// All that a shelf has, or a library of a server.
    Category(ShelfId, Option<Category>),
    /// What was downloaded.
    Downloads,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Row {
    Started(Vec<Book>),
    /// The series of the servers that have books on this device.
    Copies(Vec<Series>),
    /// The last series of a category, or of the drives, which have none.
    Latest(ShelfId, Option<Category>, Part),
    /// There is nothing to read: a server can be linked.
    Link,
    /// Something for the reader to do, in place of what a server does not bring.
    Notice(ShelfId, Notice),
}

impl Row {
    fn series(&self) -> &[Series] {
        match self {
            Self::Copies(series) => series,
            Self::Latest(.., part) => &part.series,
            Self::Started(_) | Self::Link | Self::Notice(..) => &[],
        }
    }
}

impl rows::Row for Row {
    fn count(&self) -> usize {
        match self {
            Self::Started(books) => books.len(),
            Self::Copies(series) => series.len(),
            // When there are more, the last card opens them all.
            Self::Latest(.., part) => part.series.len() + usize::from(part.more),
            Self::Link | Self::Notice(..) => 1,
        }
    }

    fn is_like(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Latest(a, of, _), Self::Latest(b, from, _)) => (a, of) == (b, from),
            (Self::Notice(a, _), Self::Notice(b, _)) => a == b,
            _ => std::mem::discriminant(self) == std::mem::discriminant(other),
        }
    }
}

/// Where the reader led the focus.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Led {
    /// It is still on the first row.
    #[default]
    Nowhere,
    Rows,
    Top,
}

/// What a shelf told of a series.
#[derive(Debug, Default)]
pub struct Told {
    /// `None` while nothing is known.
    pub(super) about: Option<About>,
    /// It was asked since the home screen was loaded: it is not asked again until
    /// the next time.
    pub(super) is_asked: bool,
}

/// What the home screen tells of a series, once the focus rests on it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct About {
    pub authors: Vec<String>,
    pub genres: Vec<String>,
    pub summary: String,
    /// How many there are.
    pub books: usize,
}

impl From<Details> for About {
    fn from(details: Details) -> Self {
        Self {
            authors: details.authors,
            genres: details.genres,
            summary: details.summary,
            books: details.books.len(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Notice {
    /// The server does not answer: it can be tried again.
    Unreachable,
    /// The server does not know the reader any more.
    SignInAgain,
    /// It failed otherwise.
    Failed,
}

#[derive(Debug, Default)]
pub struct Home {
    /// What each shelf brought.
    pub(super) brought: HashMap<ShelfId, HomeRows>,
    /// The series of some genres of each server.
    pub(super) genres: HashMap<ShelfId, Vec<(Category, Part)>>,
    /// What their genres were asked last.
    pub(super) genres_asked: HashMap<ShelfId, Request>,
    /// What is wrong with the servers that do not answer.
    pub(super) trouble: HashMap<ShelfId, Notice>,
    /// What is on this device of the books of each server.
    pub(super) copied: HashMap<ShelfId, Copied>,
    /// The shelves that have not answered yet, and what they were asked last.
    pub(super) awaited: HashMap<ShelfId, Request>,
    /// By series.
    pub(super) told: HashMap<Key, Told>,
    pub rows: Rows<Row>,
    pub(super) led: Led,
    pub tops: Vec<Top>,
    pub top: usize,
    /// Changes with what the menu and the rows hold, and not with the focus.
    pub edition: i32,
}

fn servers(shelves: &[ShelfId]) -> impl Iterator<Item = &ShelfId> {
    shelves.iter().filter(|shelf| **shelf != DRIVES)
}

impl Home {
    /// Forgets all that a shelf brought.
    pub(super) fn forget(&mut self, shelf: ShelfId) {
        self.brought.remove(&shelf);
        self.awaited.remove(&shelf);
        self.trouble.remove(&shelf);
        self.genres.remove(&shelf);
        self.genres_asked.remove(&shelf);
        self.copied.remove(&shelf);
        self.told.retain(|key, _| key.shelf != shelf);
    }

    /// Whether another shelf has a category of this name.
    pub(super) fn is_shared(&self, shelf: ShelfId, category: &Category) -> bool {
        let name = category.name.to_lowercase();
        let is_same =
            |other: &Category| other.kind == category.kind && other.name.to_lowercase() == name;
        let libraries = self.brought.iter().any(|(other, rows)| {
            let mut categories = rows.latest.iter().filter_map(|(it, _)| it.as_ref());
            *other != shelf && categories.any(is_same)
        });
        let genres = || {
            let mut all = self.genres.iter();
            all.any(|(other, rows)| *other != shelf && rows.iter().any(|(it, _)| is_same(it)))
        };
        libraries || genres()
    }

    /// Makes the rows of the home screen, and leaves the focus on the same one.
    pub(super) fn arrange(&mut self, shelves: &[ShelfId]) {
        self.edition = self.edition.wrapping_add(1);
        self.arrange_top(shelves);
        let mut started: Vec<Book> = shelves
            .iter()
            .flat_map(|shelf| match self.brought.get(shelf) {
                Some(rows) if !self.trouble.contains_key(shelf) => rows.started.clone(),
                // The server does not say: only what is here can be read.
                _ => self
                    .copied
                    .get(shelf)
                    .map_or(Vec::new(), |it| it.started.clone()),
            })
            .collect();
        // Those that were never opened stay after the others, in their order.
        started.sort_by_key(|book| std::cmp::Reverse(book.progress.at));
        let copied = shelves.iter().filter_map(|shelf| self.copied.get(shelf));
        let mut copied: Vec<Series> = copied.flat_map(|it| it.series.clone()).collect();
        copied.sort_by(|a, b| naming::order(&a.title, &b.title));
        let latest = |shelf: &ShelfId, rows: &[(Option<Category>, Part)]| {
            let rows = rows.iter().cloned();
            let shelf = *shelf;
            let rows = rows.map(|(category, part)| Row::Latest(shelf, category, part));
            rows.collect::<Vec<_>>()
        };
        let brought = |shelf: &ShelfId| {
            let rows = self.brought.get(shelf);
            rows.map_or(Vec::new(), |rows| latest(shelf, &rows.latest))
        };
        let served = |shelf: &ShelfId| {
            let mut rows = brought(shelf);
            // Where the reader would look for what it does not bring.
            rows.extend(self.trouble.get(shelf).map(|it| Row::Notice(*shelf, *it)));
            rows
        };
        let genres = |shelf: &ShelfId| {
            let rows = self.genres.get(shelf).into_iter().flatten();
            let rows = rows.map(|(genre, part)| (Some(genre.clone()), part.clone()));
            latest(shelf, &rows.collect::<Vec<_>>())
        };
        let mut rows = vec![Row::Started(started)];
        // What was just plugged in comes first.
        rows.extend(brought(&DRIVES));
        rows.push(Row::Copies(copied));
        rows.extend(servers(shelves).flat_map(served));
        rows.extend(servers(shelves).flat_map(genres));
        rows.retain(|row| rows::Row::count(row) > 0);
        if rows.is_empty() && self.awaited.is_empty() {
            rows.push(Row::Link);
        }

        let focused = self.row().map(|row| self.rows.all()[row].clone());
        self.rows.renew(rows, |old, column, new| {
            // A row where the reader never went starts with what is new.
            let is_reached = column > 0 || focused.as_ref() == Some(old);
            let held = old.series().get(column).filter(|_| is_reached)?;
            new.series().iter().position(|it| it.key == held.key)
        });
        if self.led == Led::Nowhere {
            self.rows.go_to_start();
        }
    }

    /// The row that has the focus; `None` while the menu has it.
    pub fn row(&self) -> Option<usize> {
        (self.led != Led::Top && !self.rows.all().is_empty()).then_some(self.rows.row())
    }

    /// Gives the focus to an entry of the menu.
    pub(super) fn go_to_top(&mut self, top: usize) {
        (self.led, self.top) = (Led::Top, top);
    }

    fn arrange_top(&mut self, shelves: &[ShelfId]) {
        let mut tops = vec![Top::Settings, Top::Search, Top::Home];
        for shelf in [DRIVES].iter().chain(servers(shelves)) {
            let latest = self
                .brought
                .get(shelf)
                .into_iter()
                .flat_map(|it| &it.latest);
            let filled = latest.filter(|(_, part)| part.more || !part.series.is_empty());
            tops.extend(filled.map(|(category, _)| Top::Category(*shelf, category.clone())));
        }
        if self.copied.values().any(|it| !it.books.is_empty()) {
            tops.push(Top::Downloads);
        }
        let before = std::mem::replace(&mut self.tops, tops);
        let same = before.get(self.top);
        let same = same.and_then(|top| self.tops.iter().position(|it| it == top));
        self.top = same.unwrap_or(HOME);
    }

    /// The entries of the menu that go left and right with this one. In an
    /// upright window, the pages are at the bottom.
    pub(super) fn beside(&self, top: usize, upright: bool) -> Range<usize> {
        let count = self.tops.len();
        let foot = if upright { HOME } else { count };
        if top < foot { 0..foot } else { foot..count }
    }

    /// Goes to the entry of the page that is open, or to that of the home once it
    /// is gone.
    pub(super) fn go_to_entry(&mut self, entry: Option<usize>) {
        self.go_to_top(entry.unwrap_or(HOME));
    }

    /// What is over the pages in an upright window.
    pub(super) fn go_to_search(&mut self) {
        self.go_to_top(SEARCH);
    }

    /// Goes from the menu to the row that had the focus. False when there is none.
    pub(super) fn go_to_rows(&mut self) -> bool {
        let is_filled = !self.rows.all().is_empty();
        if is_filled {
            self.led = Led::Rows;
        }
        is_filled
    }

    /// Opens the page of the menu: goes to its rows, once they are there.
    pub(super) fn open_page(&mut self) {
        if !self.go_to_rows() {
            self.led = Led::Nowhere;
        }
    }

    /// Goes to the first row, wherever the focus is.
    pub(super) fn go_to_start(&mut self) {
        self.rows.go_to_start();
        self.open_page();
    }

    /// What the home screen tells about: where the focus is among the rows, or
    /// comes back to.
    pub fn featured(&self) -> Option<Featured<'_>> {
        let (row, column) = self.rows.focused()?;
        match row {
            Row::Started(books) => books.get(column).map(Featured::Book),
            Row::Copies(series) => series.get(column).map(Featured::Series),
            Row::Latest(.., part) => part.series.get(column).map(Featured::Series),
            Row::Link | Row::Notice(..) => None,
        }
    }

    pub fn about(&self, series: &Key) -> Option<&About> {
        self.told.get(series)?.about.as_ref()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Featured<'a> {
    Book(&'a Book),
    Series(&'a Series),
}

impl Featured<'_> {
    pub fn series(&self) -> &Key {
        match self {
            Self::Book(book) => &book.series,
            Self::Series(series) => &series.key,
        }
    }
}

pub(super) fn notice(error: &shelf::Error) -> Notice {
    match error {
        shelf::Error::Server(server::Error::Unreachable(_)) => Notice::Unreachable,
        shelf::Error::Server(server::Error::Refused) => Notice::SignInAgain,
        _ => Notice::Failed,
    }
}
