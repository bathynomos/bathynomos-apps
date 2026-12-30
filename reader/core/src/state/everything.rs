//! The library of all the shelves at once: what each one lists, and what is on this
//! device of the servers that do not answer.

use std::collections::{HashMap, HashSet};

use super::home::notice;
use super::{DRIVES, Grid, Order, Page, Request, State, Subject, Top};
use crate::shelf::{self, Part, Series, ShelfId};

/// What each shelf lists, which outlives the page.
#[derive(Debug, Default)]
pub(super) struct Everything(HashMap<ShelfId, Listing>);

#[derive(Debug, Default)]
struct Listing {
    /// The last that asked for it.
    request: Request,
    /// All of it, as it was last known.
    whole: Option<Vec<Series>>,
    /// What came since it was asked for, until all of it is there.
    coming: Vec<Series>,
    is_awaited: bool,
    /// The shelf may list something else by now.
    is_old: bool,
}

impl Listing {
    fn series(&self) -> &[Series] {
        self.whole.as_deref().unwrap_or(&self.coming)
    }
}

impl State {
    /// Has all the shelves make one library, which is a page of the menu even while
    /// there is nothing in it. The home screen leaves it the series of the servers.
    pub fn join_shelves(&mut self) {
        self.home.is_joined = true;
        self.home.arrange(&self.shelves());
    }

    /// The series as this device has it, with the books that can be read without
    /// its server only; `None` when it has none of them.
    pub fn on_device<'a>(&'a self, series: &'a Series) -> Option<&'a Series> {
        if series.key.shelf == DRIVES {
            return Some(series);
        }
        let mut here = self.home.copied.get(&series.key.shelf)?.series.iter();
        here.find(|it| it.key == series.key)
    }

    fn is_everything_open(&self) -> bool {
        let grid = self.grids.first().filter(|_| self.root() == Page::Grid);
        grid.is_some_and(|grid| grid.subject == Subject::Everything)
    }

    pub(super) fn open_everything(&mut self) {
        self.open_page_of_menu(Top::Everything);
        self.open_grid(Subject::Everything);
        for shelf in self.shelves() {
            let listing = self.everything.0.get(&shelf);
            if listing.is_none_or(|it| it.is_old && !it.is_awaited) {
                self.list(shelf);
            }
        }
        self.show_everything();
    }

    /// Asks a shelf for all its series. Those that are known stay until then.
    fn list(&mut self, shelf: ShelfId) {
        let request = self.next_request();
        let listing = self.everything.0.entry(shelf).or_default();
        listing.request = request;
        listing.coming.clear();
        (listing.is_awaited, listing.is_old) = (true, false);
        self.orders.push(Order::Part {
            request,
            shelf,
            category: None,
            part: 0,
        });
    }

    /// The shelf may list something else than before.
    pub(super) fn list_again(&mut self, shelf: ShelfId) {
        if self.is_everything_open() {
            self.list(shelf);
        } else if let Some(listing) = self.everything.0.get_mut(&shelf) {
            listing.is_old = true;
        }
    }

    pub(super) fn forget_listing(&mut self, shelf: ShelfId) {
        self.everything.0.remove(&shelf);
        self.show_everything();
    }

    /// Takes a part of what a shelf lists, or gives it back when it is of a library.
    pub(super) fn learn_listing(
        &mut self,
        request: Request,
        part: usize,
        result: shelf::Result<Part>,
    ) -> Option<shelf::Result<Part>> {
        let mut listings = self.everything.0.iter_mut();
        let Some((&shelf, listing)) = listings.find(|(_, it)| it.request == request) else {
            return Some(result);
        };
        listing.is_awaited = false;
        match result {
            Ok(listed) => {
                listing.coming.extend(listed.series);
                if listed.more {
                    listing.is_awaited = true;
                    self.orders.push(Order::Part {
                        request,
                        shelf,
                        category: None,
                        part: part + 1,
                    });
                } else {
                    listing.whole = Some(std::mem::take(&mut listing.coming));
                }
            }
            Err(error) => {
                listing.is_old = true;
                if shelf != DRIVES {
                    self.home.trouble.insert(shelf, notice(&error));
                    self.home.arrange(&self.shelves());
                }
            }
        }
        self.show_everything();
        None
    }

    /// Puts what is known of every shelf on the page, if it is open.
    pub(super) fn show_everything(&mut self) {
        if !self.is_everything_open() {
            return;
        }
        let mut series = Vec::new();
        for shelf in self.shelves() {
            let listed = self
                .everything
                .0
                .get(&shelf)
                .map_or(&[][..], Listing::series);
            let copied = self.home.copied.get(&shelf);
            let copied = copied.map_or(&[][..], |it| &it.series);
            let known: HashSet<&shelf::Key> = listed.iter().map(|it| &it.key).collect();
            let others = copied.iter().filter(|it| !known.contains(&it.key));
            series.extend(listed.iter().chain(others).cloned());
        }
        let is_awaited = self.everything.0.values().any(|it| it.is_awaited);
        if let Some(Grid {
            series: shown,
            waiting,
            focus,
            ..
        }) = self.grids.first_mut()
        {
            *focus = (*focus).min(series.len().saturating_sub(1));
            (*shown, *waiting) = (series, is_awaited);
        }
        self.change_books();
    }
}
