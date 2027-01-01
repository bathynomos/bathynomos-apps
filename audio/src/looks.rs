//! How the listener looks through the pages of the music: in which order, and what
//! they leave out.

use std::cmp::Ordering;
use std::collections::{BTreeSet, HashSet};

use bathynomos_audio_core::library::{Song, sort_key};
use bathynomos_kit::choices::Choices;
use jiff::Timestamp;
use serde::{Deserialize, Serialize};

use crate::browsing::Tab;
use crate::plays::Plays;
use crate::records::Records;
use crate::track::Track;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Sorting {
    #[default]
    Name,
    Artist,
    Added,
    Played,
    Plays,
    Year,
    /// By how many albums a genre has.
    Albums,
}

impl Sorting {
    /// Those of a page, from the top of the panel; none for one that has its own order.
    pub fn of(tab: Tab) -> &'static [Self] {
        match tab {
            Tab::Albums | Tab::Songs => &[
                Self::Name,
                Self::Artist,
                Self::Added,
                Self::Played,
                Self::Plays,
                Self::Year,
            ],
            Tab::Artists => &[Self::Name, Self::Added, Self::Played, Self::Plays],
            Tab::Genres => &[Self::Name, Self::Albums, Self::Played, Self::Plays],
            Tab::Playlists => &[],
        }
    }

    /// The latest and the most come first.
    fn is_descending(self) -> bool {
        !matches!(self, Self::Name | Self::Artist)
    }
}

/// What a listener chooses one of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Facet {
    Genre,
    Decade,
    Artist,
}

/// What they want alone, or not.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Switch {
    /// Those of their list.
    Listed,
    NeverPlayed,
    Downloaded,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Filter {
    pub genre: Option<String>,
    /// Its first year.
    pub decade: Option<u32>,
    pub artist: Option<String>,
    pub listed: bool,
    pub never_played: bool,
    pub downloaded: bool,
}

impl Filter {
    pub fn is_on(&self, switch: Switch) -> bool {
        match switch {
            Switch::Listed => self.listed,
            Switch::NeverPlayed => self.never_played,
            Switch::Downloaded => self.downloaded,
        }
    }

    fn turn(&mut self, switch: Switch) {
        let switch = match switch {
            Switch::Listed => &mut self.listed,
            Switch::NeverPlayed => &mut self.never_played,
            Switch::Downloaded => &mut self.downloaded,
        };
        *switch = !*switch;
    }

    pub fn value(&self, facet: Facet) -> Option<String> {
        match facet {
            Facet::Genre => self.genre.clone(),
            Facet::Decade => self.decade.map(|it| it.to_string()),
            Facet::Artist => self.artist.clone(),
        }
    }

    fn keep(&mut self, facet: Facet, value: Option<String>) {
        match facet {
            Facet::Genre => self.genre = value,
            Facet::Decade => self.decade = value.and_then(|it| it.parse().ok()),
            Facet::Artist => self.artist = value,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Look {
    pub sorting: Sorting,
    pub is_reversed: bool,
    /// Nothing is left out when the application opens again.
    #[serde(skip)]
    pub filter: Filter,
}

/// One for each page that has several orders.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Looks {
    albums: Look,
    artists: Look,
    songs: Look,
    genres: Look,
}

impl Default for Looks {
    fn default() -> Self {
        Self {
            albums: Look::default(),
            artists: Look::default(),
            songs: Look::default(),
            genres: Look {
                sorting: Sorting::Albums,
                ..Look::default()
            },
        }
    }
}

impl Looks {
    pub fn of(&self, tab: Tab) -> Option<&Look> {
        match tab {
            Tab::Albums => Some(&self.albums),
            Tab::Artists => Some(&self.artists),
            Tab::Songs => Some(&self.songs),
            Tab::Genres => Some(&self.genres),
            Tab::Playlists => None,
        }
    }

    #[cfg(test)]
    pub fn choose_never_played(&mut self, tab: Tab) {
        if let Some(look) = self.of_mut(tab) {
            look.filter.never_played = true;
        }
    }

    fn of_mut(&mut self, tab: Tab) -> Option<&mut Look> {
        match tab {
            Tab::Albums => Some(&mut self.albums),
            Tab::Artists => Some(&mut self.artists),
            Tab::Songs => Some(&mut self.songs),
            Tab::Genres => Some(&mut self.genres),
            Tab::Playlists => None,
        }
    }
}

/// What the songs are told apart by, beside what they tell themselves.
#[derive(Clone, Copy)]
pub struct Known<'a> {
    pub records: &'a Records,
    pub plays: &'a Plays,
    /// Those that were copied from a server.
    pub downloaded: &'a HashSet<&'a str>,
}

/// The places in the records of what a page shows, in the order that it shows it.
#[derive(Debug, Default)]
pub struct Orders {
    albums: Vec<usize>,
    artists: Vec<usize>,
    songs: Vec<usize>,
    genres: Vec<usize>,
    playlists: Vec<usize>,
}

impl Orders {
    pub fn new(looks: &Looks, known: Known) -> Self {
        let records = known.records;
        let listed = records.listed();
        let plays = known.plays.as_in(records);
        let albums = records.albums().iter().map(|album| Item {
            artist: album.artist.as_deref(),
            albums: 1,
            songs: album.songs.iter().collect(),
        });
        let artists = records.artists().iter().map(|artist| {
            let albums = artist.albums.iter();
            let albums = albums.filter_map(|&it| records.albums().get(it));
            Item {
                artist: Some(&artist.name),
                albums: artist.albums.len(),
                songs: albums.flat_map(|it| &it.songs).collect(),
            }
        });
        let song = |id: &String| records.find(id).map(Track::song);
        let songs = records.songs().iter().map(|id| Item {
            artist: song(id).and_then(|song| song.artist.as_deref()),
            albums: 1,
            songs: song(id).into_iter().collect(),
        });
        let genres = records.genres().iter().map(|genre| Item {
            artist: None,
            albums: genre.albums.len(),
            songs: genre.songs.iter().filter_map(song).collect(),
        });
        let sieve = |look| Sieve {
            look,
            genre: look.filter.genre.as_deref().map(sort_key),
            artist: look.filter.artist.as_deref().map(sort_key),
            plays: &plays,
            downloaded: known.downloaded,
            listed: &listed,
        };
        Self {
            albums: sieve(&looks.albums).sort(albums),
            artists: sieve(&looks.artists).sort(artists),
            songs: sieve(&looks.songs).sort(songs),
            genres: sieve(&looks.genres).sort(genres),
            playlists: (0..records.playlists().len()).collect(),
        }
    }

    pub fn of(&self, tab: Tab) -> &[usize] {
        match tab {
            Tab::Albums => &self.albums,
            Tab::Artists => &self.artists,
            Tab::Songs => &self.songs,
            Tab::Genres => &self.genres,
            Tab::Playlists => &self.playlists,
        }
    }
}

/// What a page shows one of.
struct Item<'a> {
    artist: Option<&'a str>,
    albums: usize,
    songs: Vec<&'a Song>,
}

/// Lets through what the listener looks for, in the order that they chose.
struct Sieve<'a> {
    look: &'a Look,
    /// The names that are wanted, as they are compared.
    genre: Option<String>,
    artist: Option<String>,
    plays: &'a Plays,
    downloaded: &'a HashSet<&'a str>,
    listed: &'a HashSet<&'a str>,
}

impl Sieve<'_> {
    /// The items come by name. Those of which the rank is not known are at the end.
    fn sort<'b>(&self, items: impl Iterator<Item = Item<'b>>) -> Vec<usize> {
        let items = items.enumerate().filter(|(_, item)| self.lets(item));
        let mut ranked: Vec<_> = items
            .map(|(place, item)| (self.rank(place, &item), place))
            .collect();
        let is_backwards = self.look.sorting.is_descending() != self.look.is_reversed;
        ranked.sort_by(|(one, place), (other, next)| {
            let order = match (one, other) {
                (Some(one), Some(other)) if is_backwards => other.cmp(one),
                (Some(one), Some(other)) => one.cmp(other),
                (Some(_), None) => Ordering::Less,
                (None, Some(_)) => Ordering::Greater,
                (None, None) => Ordering::Equal,
            };
            order.then(place.cmp(next))
        });
        ranked.into_iter().map(|(_, place)| place).collect()
    }

    fn rank(&self, place: usize, item: &Item) -> Option<Rank> {
        let plays = self.plays;
        let songs = || item.songs.iter().copied();
        let time = |time: Option<Timestamp>| Some(Rank::Number(time?.as_nanosecond()));
        match self.look.sorting {
            Sorting::Name => Some(Rank::Number(place as i128)),
            Sorting::Artist => item.artist.map(|it| Rank::Text(sort_key(it))),
            Sorting::Added => time(songs().filter_map(|song| song.added).max()),
            Sorting::Played => time(songs().filter_map(|song| plays.last(song)).max()),
            Sorting::Plays => {
                let times = songs().map(|song| i128::from(plays.times(song)));
                Some(Rank::Number(times.sum()))
            }
            Sorting::Year => {
                let year = songs().filter_map(|song| song.year).max();
                year.map(|it| Rank::Number(it.into()))
            }
            Sorting::Albums => Some(Rank::Number(item.albums as i128)),
        }
    }

    /// One of its songs is wanted, and none of them was played when they are to be new.
    fn lets(&self, item: &Item) -> bool {
        let filter = &self.look.filter;
        if *filter == Filter::default() {
            return true;
        }
        let is_new = |song: &&Song| self.plays.times(song) == 0;
        item.songs.iter().any(|song| self.wants(song))
            && (!filter.never_played || item.songs.iter().all(is_new))
    }

    fn wants(&self, song: &Song) -> bool {
        let filter = &self.look.filter;
        let makers = song.album_artist.iter().chain(&song.artist);
        let is_of_decade = |decade| song.year.map(decade_of) == Some(decade);
        filter.decade.is_none_or(is_of_decade)
            && (!filter.listed || self.listed.contains(&*song.id))
            && (!filter.downloaded || self.downloaded.contains(&*song.id))
            && is_one_of(song.genres.iter(), self.genre.as_deref())
            && is_one_of(makers, self.artist.as_deref())
    }
}

/// Any name will do when none is wanted.
fn is_one_of<'a>(mut names: impl Iterator<Item = &'a String>, wanted: Option<&str>) -> bool {
    wanted.is_none_or(|wanted| names.any(|name| sort_key(name) == wanted))
}

/// What one is before another by.
#[derive(PartialEq, Eq, PartialOrd, Ord)]
enum Rank {
    Text(String),
    Number(i128),
}

fn decade_of(year: u32) -> u32 {
    year - year % 10
}

/// What the panel over the page is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sheet {
    Sorting,
    Filter,
    Values(Facet),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Line {
    Sorting(Sorting),
    Reversed,
    Facet(Facet),
    /// Any value of the facet.
    Any,
    /// By its place.
    Value(usize),
    Switch(Switch),
    Clear,
}

/// What a page can be sorted by, or what it can leave out.
#[derive(Debug)]
pub struct Panel {
    tab: Tab,
    sheet: Sheet,
    /// Those of the facet that is open.
    values: Vec<String>,
    pub lines: Choices<Line>,
}

impl Panel {
    /// With the focus on what is chosen now.
    pub fn new(tab: Tab, sheet: Sheet, looks: &Looks, known: Known) -> Self {
        let look = looks.of(tab);
        let mut values = Vec::new();
        let mut held = None;
        let lines: Vec<_> = match sheet {
            Sheet::Sorting => {
                held = look.map(|look| Line::Sorting(look.sorting));
                let sortings = Sorting::of(tab).iter().copied().map(Line::Sorting);
                sortings.chain([Line::Reversed]).collect()
            }
            Sheet::Filter => {
                let facets = [Facet::Genre, Facet::Decade, Facet::Artist].into_iter();
                let facets = facets.filter(|&facet| {
                    let is_wanted = facet != Facet::Artist || tab != Tab::Artists;
                    is_wanted && !values_of(facet, known.records).is_empty()
                });
                let switches = [
                    (!known.records.listed().is_empty()).then_some(Switch::Listed),
                    Some(Switch::NeverPlayed),
                    (!known.downloaded.is_empty()).then_some(Switch::Downloaded),
                ];
                let switches = switches.into_iter().flatten().map(Line::Switch);
                let lines = facets.map(Line::Facet).chain(switches);
                lines.chain([Line::Clear]).collect()
            }
            Sheet::Values(facet) => {
                values = values_of(facet, known.records);
                let chosen = look.and_then(|look| look.filter.value(facet));
                let chosen = values.iter().position(|it| Some(it) == chosen.as_ref());
                held = chosen.map(Line::Value);
                let all = (0..values.len()).map(Line::Value);
                [Line::Any].into_iter().chain(all).collect()
            }
        };
        let mut lines = Choices::new(lines);
        lines.hold(held);
        Self {
            tab,
            sheet,
            values,
            lines,
        }
    }

    pub fn sheet(&self) -> Sheet {
        self.sheet
    }

    pub fn tab(&self) -> Tab {
        self.tab
    }

    pub fn value(&self, place: usize) -> Option<&str> {
        self.values.get(place).map(String::as_str)
    }

    /// The music changed: the same line has the focus, if it is still there.
    pub fn renewed(&self, looks: &Looks, known: Known) -> Self {
        let mut new = Self::new(self.tab, self.sheet, looks, known);
        let held = match self.lines.held() {
            Some(Line::Value(place)) => {
                let mut values = new.values.iter();
                let place = values.position(|it| Some(&**it) == self.value(place));
                place.map(Line::Value)
            }
            held => held,
        };
        new.lines.hold(held);
        new
    }

    /// Does what the listener chose, and tells what the panel is about then; `None`
    /// once it is done with.
    pub fn choose(&self, line: Line, looks: &mut Looks) -> Option<Sheet> {
        let look = looks.of_mut(self.tab)?;
        match (line, self.sheet) {
            (Line::Sorting(sorting), _) => {
                look.sorting = sorting;
                return None;
            }
            (Line::Reversed, _) => look.is_reversed = !look.is_reversed,
            (Line::Facet(facet), _) => return Some(Sheet::Values(facet)),
            (Line::Any, Sheet::Values(facet)) => look.filter.keep(facet, None),
            (Line::Value(place), Sheet::Values(facet)) => {
                let value = self.value(place).map(str::to_owned);
                look.filter.keep(facet, value);
            }
            (Line::Any | Line::Value(_), _) => {}
            (Line::Switch(switch), _) => look.filter.turn(switch),
            (Line::Clear, _) => look.filter = Filter::default(),
        }
        Some(self.over().unwrap_or(self.sheet))
    }

    /// The one that this one came from.
    pub fn over(&self) -> Option<Sheet> {
        matches!(self.sheet, Sheet::Values(_)).then_some(Sheet::Filter)
    }
}

/// What a facet can be, as the filter keeps it. The last decade comes first.
fn values_of(facet: Facet, records: &Records) -> Vec<String> {
    match facet {
        Facet::Genre => {
            let genres = records.genres().iter();
            genres.map(|it| it.name.clone()).collect()
        }
        Facet::Artist => {
            let artists = records.artists().iter();
            artists.map(|it| it.name.clone()).collect()
        }
        Facet::Decade => {
            let songs = records.albums().iter().flat_map(|it| &it.songs);
            let decades = songs.filter_map(|song| song.year.map(decade_of));
            let decades: BTreeSet<_> = decades.collect();
            decades.iter().rev().map(ToString::to_string).collect()
        }
    }
}
