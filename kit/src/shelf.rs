//! What was downloaded, as one list: a film or a book alone is a line, and so are
//! all those of one set, which open as a list of their own.

use std::borrow::Cow;
use std::collections::HashMap;

use bathynomos_controller::buttons::Button;

/// A copy, as the list needs to know it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub id: String,
    /// What it is part of, such as a series.
    pub set: Option<String>,
    /// Among the others of its set.
    pub order: (u32, u32),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Line {
    /// The entry at this place of those that were given.
    One(usize),
    /// Those of a set, in their order.
    Set(Vec<usize>),
}

/// What is asked of the application.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Chosen {
    /// To open this entry.
    Open(usize),
    /// To give up its copy, or to remove it.
    Discard(usize),
}

#[derive(Debug, Default)]
pub struct Shelf {
    entries: Vec<Entry>,
    /// All of them. Those that came last are first.
    all: Vec<Line>,
    /// Those of the open set.
    members: Vec<Line>,
    /// The set whose list is open.
    open: Option<String>,
    place: usize,
    /// The focus is on what the line offers besides being opened.
    on_action: bool,
    /// Where the focus was among the lines, under the open set.
    under: usize,
}

impl Shelf {
    /// Takes the copies as they now are. The focus stays on its line.
    pub fn show(&mut self, entries: Vec<Entry>) {
        let focused = self.key(self.place);
        self.entries = entries;
        self.all = lines(&self.entries);
        if let Some(set) = &self.open {
            self.members = self.lines_of(Some(set)).into_owned();
            if self.members.is_empty() {
                self.open = None;
                self.place = self.under;
            }
        }
        let count = self.lines().len();
        let kept = (0..count).find(|&place| self.key(place) == focused);
        match kept {
            Some(place) => self.place = place,
            None => {
                self.place = self.place.min(count.saturating_sub(1));
                self.on_action = false;
            }
        }
    }

    /// The one that a [`Line`] or a [`Chosen`] tells the place of.
    pub fn entry(&self, place: usize) -> &Entry {
        &self.entries[place]
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// The set whose list is open.
    pub fn open_set(&self) -> Option<&str> {
        self.open.as_deref()
    }

    /// Those that are listed now.
    pub fn lines(&self) -> &[Line] {
        if self.open.is_some() {
            &self.members
        } else {
            &self.all
        }
    }

    /// Those of a set, or with no set all of them, whichever is listed now.
    pub fn lines_of(&self, set: Option<&str>) -> Cow<'_, [Line]> {
        let Some(set) = set else {
            return Cow::Borrowed(&self.all);
        };
        let members = self.all.iter().find_map(|line| match line {
            Line::Set(members) if self.set_of(members) == Some(set) => Some(members),
            _ => None,
        });
        let members = members.into_iter().flatten();
        members.map(|&member| Line::One(member)).collect()
    }

    pub fn place(&self) -> usize {
        self.place
    }

    pub fn on_action(&self) -> bool {
        self.on_action
    }

    /// Moves the focus, and tells whether it did.
    pub fn press(&mut self, button: Button) -> bool {
        let before = (self.place, self.on_action);
        match button {
            Button::Up => self.go(self.place.saturating_sub(1)),
            Button::Down => self.go(self.place + 1),
            // To what the line offers, which a set does not.
            Button::Right => {
                self.on_action = matches!(self.lines().get(self.place), Some(Line::One(_)));
            }
            Button::Left => self.on_action = false,
            _ => {}
        }
        before != (self.place, self.on_action)
    }

    /// The focus on the line at this place. Tells whether there is one.
    pub fn point(&mut self, place: usize, on_action: bool) -> bool {
        let is_there = match self.lines().get(place) {
            Some(Line::One(_)) => true,
            Some(Line::Set(_)) => !on_action,
            None => false,
        };
        if is_there {
            (self.place, self.on_action) = (place, on_action);
        }
        is_there
    }

    pub fn confirm(&mut self) -> Option<Chosen> {
        match self.lines().get(self.place)? {
            &Line::One(entry) if self.on_action => Some(Chosen::Discard(entry)),
            &Line::One(entry) => Some(Chosen::Open(entry)),
            Line::Set(members) => {
                let set = self.set_of(members)?.to_owned();
                self.members = members.iter().map(|&it| Line::One(it)).collect();
                self.open = Some(set);
                (self.under, self.place) = (self.place, 0);
                None
            }
        }
    }

    /// Leaves the list of a set. Tells whether there was one.
    pub fn back(&mut self) -> bool {
        let Some(set) = self.open.take() else {
            return false;
        };
        // Its line may have moved among the others since it was opened.
        let line = (true, set);
        let mut places = 0..self.lines().len();
        let place = places.find(|&place| self.key(place).as_ref() == Some(&line));
        (self.place, self.on_action) = (place.unwrap_or(self.under), false);
        true
    }

    fn go(&mut self, place: usize) {
        let Some(line) = self.lines().get(place) else {
            return;
        };
        self.on_action &= matches!(line, Line::One(_));
        self.place = place;
    }

    fn set_of(&self, members: &[usize]) -> Option<&str> {
        self.entries[*members.first()?].set.as_deref()
    }

    /// What tells the line at this place from the others.
    fn key(&self, place: usize) -> Option<(bool, String)> {
        match self.lines().get(place)? {
            &Line::One(entry) => Some((false, self.entries[entry].id.clone())),
            Line::Set(members) => Some((true, self.set_of(members)?.to_owned())),
        }
    }
}

/// What there is to list of these: each alone, or as one line with those of its set.
fn lines(entries: &[Entry]) -> Vec<Line> {
    let mut sets: HashMap<&str, Vec<usize>> = HashMap::new();
    for (place, entry) in entries.iter().enumerate() {
        if let Some(set) = &entry.set {
            sets.entry(set).or_default().push(place);
        }
    }
    let last = entries.iter().enumerate().rev();
    let lines = last.filter_map(|(place, entry)| {
        let Some(set) = &entry.set else {
            return Some(Line::One(place));
        };
        // The line of a set is where the last of it is.
        let mut members = sets.remove(set.as_str())?;
        members.sort_by_key(|&it| entries[it].order);
        Some(Line::Set(members))
    });
    lines.collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(id: &str, set: Option<&str>, number: u32) -> Entry {
        Entry {
            id: id.to_owned(),
            set: set.map(ToOwned::to_owned),
            order: (1, number),
        }
    }

    fn shelf() -> Shelf {
        let mut shelf = Shelf::default();
        shelf.show(vec![
            entry("b", Some("series"), 2),
            entry("a", Some("series"), 1),
            entry("film", None, 0),
        ]);
        shelf
    }

    #[test]
    fn a_set_is_one_line_which_opens_in_its_order() {
        let mut shelf = shelf();
        assert_eq!(shelf.lines(), [Line::One(2), Line::Set(vec![1, 0])]);
        shelf.press(Button::Down);
        shelf.press(Button::Right);
        assert!(!shelf.on_action());
        assert_eq!(shelf.confirm(), None);
        assert_eq!(shelf.lines(), [Line::One(1), Line::One(0)]);
        assert_eq!(shelf.confirm(), Some(Chosen::Open(1)));
        assert!(shelf.back());
        assert_eq!(shelf.place(), 1);
        assert!(!shelf.back());
    }

    #[test]
    fn a_line_offers_to_discard_its_copy() {
        let mut shelf = shelf();
        shelf.press(Button::Right);
        assert_eq!(shelf.confirm(), Some(Chosen::Discard(2)));
    }

    #[test]
    fn the_focus_stays_on_its_line_as_copies_come_and_go() {
        let mut shelf = shelf();
        shelf.press(Button::Down);
        shelf.show(vec![
            entry("a", Some("series"), 1),
            entry("film", None, 0),
            entry("other", None, 0),
        ]);
        assert_eq!(shelf.place(), 2);
        shelf.confirm();
        shelf.show(vec![entry("film", None, 0)]);
        assert_eq!(shelf.open_set(), None);
        assert_eq!(shelf.place(), 0);
    }
}
