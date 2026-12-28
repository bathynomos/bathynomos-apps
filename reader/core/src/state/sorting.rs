//! How a library is looked through: by title, or first by those who made its series,
//! or by their years.

use std::collections::HashMap;

use crate::naming;
use crate::shelf::Series;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Sorting {
    #[default]
    Titles,
    Authors,
    Years,
}

/// The parts of the page of a library, from its top.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Zone {
    Sortings,
    Groups,
    #[default]
    Cards,
}

/// The series of an author, or of a year.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Group {
    /// Empty for those of which it is not known.
    pub name: String,
    /// Where they are in the library.
    series: Vec<usize>,
}

impl Group {
    pub fn count(&self) -> usize {
        self.series.len()
    }
}

#[derive(Debug, Default)]
pub struct Sorted {
    sorting: Sorting,
    /// Those that would tell something. None if there is nothing to choose.
    offered: Vec<Sorting>,
    pub(super) zone: Zone,
    groups: Vec<Group>,
    group: usize,
}

impl Sorted {
    pub fn sorting(&self) -> Sorting {
        self.sorting
    }

    pub fn offered(&self) -> &[Sorting] {
        &self.offered
    }

    pub fn zone(&self) -> Zone {
        self.zone
    }

    /// None while the series are sorted by title.
    pub fn groups(&self) -> &[Group] {
        &self.groups
    }

    pub fn group(&self) -> usize {
        self.group
    }

    /// Where the series at this place among those that are shown is in the library.
    pub(super) fn index(&self, place: usize) -> usize {
        match self.groups.get(self.group) {
            Some(group) => group.series.get(place).copied().unwrap_or(usize::MAX),
            None => place,
        }
    }

    /// Where the series at this place in the library is among those that are shown.
    pub(super) fn place(&self, index: usize) -> Option<usize> {
        match self.groups.get(self.group) {
            Some(group) => group.series.iter().position(|it| *it == index),
            None => Some(index),
        }
    }

    /// How many are shown, of `all` that the library has.
    pub(super) fn count(&self, all: usize) -> usize {
        self.groups.get(self.group).map_or(all, Group::count)
    }

    /// Follows what the library has now. What was chosen stays, if it is still there.
    pub(super) fn follow(&mut self, series: &[Series]) {
        let tells = |sorting: &Sorting| {
            let groups = grouped(series, *sorting);
            groups.iter().filter(|it| !it.name.is_empty()).count() > 1
        };
        let others = [Sorting::Authors, Sorting::Years].into_iter().filter(tells);
        self.offered = others.collect();
        if !self.offered.is_empty() {
            self.offered.insert(0, Sorting::Titles);
        }
        if !self.offered.contains(&self.sorting) {
            self.sorting = Sorting::Titles;
        }
        self.arrange(series);
    }

    fn arrange(&mut self, series: &[Series]) {
        let held = self.groups.get(self.group).map(|it| it.name.clone());
        self.groups = grouped(series, self.sorting);
        let same = self
            .groups
            .iter()
            .position(|it| Some(&it.name) == held.as_ref());
        self.group = same.unwrap_or_default();
        let is_there = match self.zone {
            Zone::Sortings => !self.offered.is_empty(),
            Zone::Groups => !self.groups.is_empty(),
            Zone::Cards => true,
        };
        if !is_there {
            self.zone = Zone::Cards;
        }
    }

    /// Sorts the library so; `false` if it already is, or cannot be.
    pub(super) fn sort(&mut self, place: usize, series: &[Series]) -> bool {
        match self.offered.get(place) {
            Some(sorting) if *sorting != self.sorting => {
                self.sorting = *sorting;
                self.groups.clear();
                self.arrange(series);
                true
            }
            _ => false,
        }
    }

    /// Shows the series of this group; `false` if there is none, or they are shown.
    pub(super) fn show(&mut self, group: usize) -> bool {
        let changes = group != self.group && group < self.groups.len();
        if changes {
            self.group = group;
        }
        changes
    }

    /// The place of what the library is sorted by, among what is offered.
    pub fn chosen(&self) -> usize {
        let mut offered = self.offered.iter();
        offered
            .position(|it| *it == self.sorting)
            .unwrap_or_default()
    }
}

/// The authors in alphabetical order, or the years from the last; those of which it
/// is not known are at the end.
fn grouped(series: &[Series], sorting: Sorting) -> Vec<Group> {
    let mut groups: HashMap<String, Vec<usize>> = HashMap::new();
    for (index, one) in series.iter().enumerate() {
        let names = match sorting {
            Sorting::Titles => return Vec::new(),
            Sorting::Authors if !one.authors.is_empty() => one.authors.clone(),
            Sorting::Authors => vec![String::new()],
            Sorting::Years => vec![one.year.map(|it| it.to_string()).unwrap_or_default()],
        };
        for name in names {
            groups.entry(name).or_default().push(index);
        }
    }
    let groups = groups.into_iter();
    let mut groups: Vec<Group> = groups
        .map(|(name, series)| Group { name, series })
        .collect();
    groups.sort_by(|a, b| {
        let names = match sorting {
            Sorting::Years => naming::order(&b.name, &a.name),
            _ => naming::order(&a.name, &b.name).then_with(|| a.name.cmp(&b.name)),
        };
        a.name.is_empty().cmp(&b.name.is_empty()).then(names)
    });
    groups
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shelf::Key;

    fn library(names: &[&str]) -> Vec<Series> {
        let named = names.iter().map(|name| {
            let id = (*name).to_owned();
            Series::named(Key { shelf: 0, id }, name)
        });
        named.collect()
    }

    fn groups(sorted: &Sorted) -> Vec<(&str, usize)> {
        let groups = sorted.groups().iter();
        groups.map(|it| (&*it.name, it.count())).collect()
    }

    #[test]
    fn a_library_is_sorted_by_what_is_known() {
        let series = library(&[
            "Alone",
            "Blake by Bo Lin & Ada Morel (Orchard, 2019)",
            "Citadel by Ada Morel (Orchard, 2021)",
        ]);
        let mut sorted = Sorted::default();
        sorted.follow(&series);
        assert_eq!(
            sorted.offered(),
            [Sorting::Titles, Sorting::Authors, Sorting::Years]
        );
        assert_eq!((sorted.count(3), sorted.index(2)), (3, 2));
        assert!(sorted.sort(1, &series));
        assert_eq!(groups(&sorted), [("Ada Morel", 2), ("Bo Lin", 1), ("", 1)]);
        assert_eq!((sorted.count(3), sorted.index(1)), (2, 2));
        assert_eq!((sorted.place(2), sorted.place(0)), (Some(1), None));
        assert!(sorted.sort(2, &series));
        assert_eq!(groups(&sorted), [("2021", 1), ("2019", 1), ("", 1)]);
    }

    #[test]
    fn a_library_that_tells_nothing_offers_nothing() {
        for names in [
            &["Alone", "Blake"][..],
            &["Alone", "Blake by Ada Morel (Orchard, 2019)"],
        ] {
            let mut sorted = Sorted::default();
            sorted.follow(&library(names));
            assert!(sorted.offered().is_empty());
        }
    }

    #[test]
    fn a_group_stays_while_the_library_grows() {
        let mut series = library(&["Blake (2019)", "Citadel (2021)"]);
        let mut sorted = Sorted::default();
        sorted.follow(&series);
        assert!(sorted.sort(1, &series) && sorted.show(1) && !sorted.show(2));
        series.extend(library(&["Meridian (2020)"]));
        sorted.follow(&series);
        assert_eq!((sorted.group(), sorted.index(0)), (2, 0));
        // The years are gone, and the choice with them.
        sorted.zone = Zone::Groups;
        sorted.follow(&library(&["Alone"]));
        assert_eq!(sorted.sorting(), Sorting::Titles);
        assert_eq!((sorted.zone(), sorted.count(1)), (Zone::Cards, 1));
    }
}
