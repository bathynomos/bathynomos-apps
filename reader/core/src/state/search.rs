//! The page where the reader looks for a series: the letters on the left, and what
//! the shelves find as they are typed on the right.

use std::collections::{HashMap, HashSet};

use hearth_controller::buttons::Button;
use hearth_kit::letter_pad::LetterPad;

use super::{Order, Page, State, Subject, walk};
use crate::shelf::{Series, ShelfId};

#[derive(Debug, Default)]
pub struct Search {
    pub(super) pad: LetterPad,
    /// The focus is on what is found, or gets back there.
    pub(super) is_on_found: bool,
}

impl Search {
    pub fn pad(&self) -> &LetterPad {
        &self.pad
    }

    pub fn is_on_found(&self) -> bool {
        self.is_on_found
    }
}

impl State {
    /// The search, while it is the page of the menu.
    pub fn search(&self) -> Option<&Search> {
        (self.root() == Page::Search).then_some(&self.search)
    }

    /// The letters are too slow to follow on this screen: a search asks for all its
    /// words, then shows what it found.
    pub fn ask_for_whole_words(&mut self) {
        self.asks_for_words = true;
    }

    pub(super) fn open_search(&mut self) {
        self.open_page_of_menu(Page::Search);
        self.search = Search::default();
        self.open_grid(Subject::Search(String::new()));
        self.offer_latest();
    }

    /// Before anything is typed, shows what came last.
    pub(super) fn offer_latest(&mut self) {
        if self.root() != Page::Search || !self.search.pad.text().trim().is_empty() {
            return;
        }
        let request = self.next_request();
        let series = self.latest();
        if let Some(grid) = self.grids.first_mut() {
            let held = grid.series.get(grid.focus).map(|it| &it.key);
            let same = series.iter().position(|it| Some(&it.key) == held);
            grid.focus = same.unwrap_or_default();
            grid.series = series;
            grid.subject = Subject::Search(String::new());
            // What was looked for before may still come.
            (grid.request, grid.waiting, grid.trouble) = (request, false, None);
        }
        self.leave_what_is_empty();
        self.change_books();
    }

    fn latest(&self) -> Vec<Series> {
        let shelves = self.shelves();
        let brought = shelves.iter().filter_map(|it| self.home.brought.get(it));
        let latest = brought.flat_map(|rows| &rows.latest);
        let mut seen = HashSet::new();
        let series = latest.flat_map(|(_, part)| &part.series);
        series
            .filter(|it| seen.insert(it.key.clone()))
            .cloned()
            .collect()
    }

    /// Nothing is typed any more for a while: has the shelves searched, unless they
    /// were for the same words.
    pub fn look(&mut self) {
        let words = self.search.pad.text().trim().to_owned();
        let Some(grid) = self.grids.first() else {
            return;
        };
        if self.root() != Page::Search
            || words.is_empty()
            || grid.subject == Subject::Search(words.clone())
        {
            return;
        }
        self.ask_shelves(words, Vec::new());
    }

    /// The shelves may have something else: asks them again for the same words.
    /// What they found stays until they answer.
    pub(super) fn search_again(&mut self) {
        if self.root() != Page::Search {
            return;
        }
        if let Some(grid) = self.grids.first_mut()
            && let Subject::Search(words) = &grid.subject
            && !words.is_empty()
        {
            let (words, found) = (words.clone(), std::mem::take(&mut grid.found));
            self.ask_shelves(words, found);
        }
    }

    /// Has the shelves searched, which have `found` this so far.
    fn ask_shelves(&mut self, words: String, found: Vec<(ShelfId, Option<Vec<Series>>)>) {
        let request = self.next_request();
        let shelves = self.shelves();
        if let Some(grid) = self.grids.first_mut() {
            let mut found: HashMap<_, _> = found.into_iter().collect();
            let found = shelves.iter().map(|it| (*it, found.remove(it).flatten()));
            grid.found = found.collect();
            grid.waiting = grid.found.iter().any(|(_, found)| found.is_none());
            grid.subject = Subject::Search(words.clone());
            (grid.request, grid.trouble) = (request, None);
        }
        self.order_search(request, &shelves, &words);
    }

    pub(super) fn order_search(&mut self, request: u64, shelves: &[ShelfId], words: &str) {
        self.orders
            .extend(shelves.iter().map(|shelf| Order::Search {
                request,
                shelf: *shelf,
                words: words.to_owned(),
            }));
    }

    /// The keyboard of the system gives the whole text.
    pub fn look_for(&mut self, text: &str) {
        if self.page() == Page::Search {
            self.search.pad.type_all(text);
            self.search.is_on_found = false;
            self.offer_latest();
        }
    }

    /// The focus does not stay among series that are gone.
    pub(super) fn leave_what_is_empty(&mut self) {
        let is_empty = self.grids.first().is_none_or(|it| it.series.is_empty());
        self.search.is_on_found &= !is_empty;
    }

    /// Whether the button that confirms acts again while it is held.
    pub fn erases(&self) -> bool {
        self.page() == Page::Search
            && !self.is_in_menu()
            && !self.search.is_on_found
            && self.search.pad.repeats()
    }

    pub(super) fn press_search(&mut self, button: Button) {
        if self.search.is_on_found {
            return self.press_found(button);
        }
        let is_upright = self.is_upright();
        let is_empty = self.grids.first().is_none_or(|it| it.series.is_empty());
        match button {
            Button::Confirm => {
                self.search.pad.press();
                self.offer_latest();
            }
            Button::Back => self.go_to_menu(),
            _ if self.search.pad.move_focus(button) => {}
            Button::Right if !is_upright && !is_empty => self.search.is_on_found = true,
            Button::Up if is_upright && !is_empty => self.search.is_on_found = true,
            Button::Up => self.rise(),
            Button::Down if is_upright => self.go_to_menu(),
            _ => self.nudge(button),
        }
    }

    fn press_found(&mut self, button: Button) {
        let columns = self.columns;
        let is_upright = self.is_upright();
        let Some(grid) = self.grids.first_mut() else {
            return;
        };
        match walk(grid.focus, grid.series.len(), columns, button) {
            Some(focus) => grid.focus = focus,
            None => match button {
                Button::Confirm => {
                    if let Some(series) = grid.series.get(grid.focus).cloned() {
                        self.open_series(series);
                    }
                }
                Button::Back => self.go_to_menu(),
                Button::Left if !is_upright => self.search.is_on_found = false,
                Button::Down if is_upright => {
                    self.search.is_on_found = false;
                    self.search.pad.go_to_first_line();
                }
                Button::Up => self.rise(),
                _ => self.nudge(button),
            },
        }
    }

    /// A finger touched a letter, in the first row, or a series.
    pub(super) fn choose_in_search(&mut self, row: usize, column: usize) {
        let is_there = match row {
            0 => self.search.pad.point(column),
            _ => match self.grids.first_mut() {
                Some(grid) if column < grid.series.len() => {
                    grid.focus = column;
                    true
                }
                _ => false,
            },
        };
        if is_there {
            self.search.is_on_found = row > 0;
            self.is_in_menu = false;
            self.press(Button::Confirm);
        }
    }
}
