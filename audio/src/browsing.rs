//! Where the listener is among all that they have: the pages of the menu, and the
//! artist and the album that stand over them. It decides what each button does.

use std::cmp::Reverse;
use std::collections::HashSet;
use std::sync::Arc;

use bathynomos_audio_core::book::{Book, Bookmark};
use bathynomos_audio_core::directory::Suggestion;
use bathynomos_audio_core::downloads::{Copies, Download, Progress};
use bathynomos_audio_core::library::{self, ALBUMS_PER_ROW, Song};
use bathynomos_audio_core::server::Stop;
use bathynomos_controller::buttons::Button;
use bathynomos_design::navigation::Direction;
use bathynomos_kit::choices;
use bathynomos_kit::grid::{self, Step};
use bathynomos_kit::item::{Focus, Layout};
use bathynomos_kit::menu::{self, Entry, Menu};
use bathynomos_kit::rows::{self, Rows};
use bathynomos_kit::shelf::Line;
use jiff::Timestamp;

use crate::books::Books;
use crate::kept::{Kept, Wish};
use crate::looks::{Known, Line as Chosen, Look, Looks, Orders, Panel, Sheet};
use crate::options::{Choice, Deed, Options, Subject};
use crate::playing::{beside, direction_of};
use crate::plays::Plays;
use crate::queue::Queue;
use crate::records::{Card, Records};
use crate::search::{self, Hit, Kind, Search, Step as Found};
use crate::track::Track;

/// The most albums that are remembered as played.
const REMEMBERED: usize = 100;

/// A page of the menu.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Section {
    #[default]
    Home,
    Books,
    Podcasts,
    Music,
    /// What was downloaded from the server.
    Downloads,
    Search,
    Settings,
}

impl Entry for Section {
    const HOME: Self = Self::Home;

    fn stays_on_top(&self) -> bool {
        matches!(self, Self::Settings | Self::Search)
    }
}

/// What the page of the music shows, from left to right.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Tab {
    #[default]
    Albums,
    Artists,
    Songs,
    Genres,
    Playlists,
}

impl Tab {
    const ALL: [Self; 5] = [
        Self::Albums,
        Self::Artists,
        Self::Songs,
        Self::Genres,
        Self::Playlists,
    ];
}

/// What is over the cards of a page of the music, beside its tabs.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Tool {
    /// It opens what the page can be sorted by.
    #[default]
    Sort,
    /// It opens what the page can leave out.
    Filter,
    /// It plays all that the page shows, mixed.
    Shuffle,
}

/// The parts of a page of the music, from its top.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum Zone {
    Tabs,
    Tools,
    #[default]
    Cards,
}

/// What the settings have, from the top to the bottom.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Setting {
    /// The one at this place.
    Server(usize),
    /// Signs out of the one at this place, which refuses the listener.
    SignOut(usize),
    /// Links another one.
    #[default]
    AnotherServer,
    /// Whether the application may read them.
    Drives,
    /// Whether the downloads may use it.
    MobileData,
    /// The newer versions of the application.
    Updates,
    /// Whether what is heard is written down, day by day.
    History,
    /// What was written down is removed.
    EraseHistory,
}

/// What browsing asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sign {
    /// There is nothing in this direction; `None` for a button that does nothing.
    Nudge(Option<Direction>),
    /// The listener leaves the application.
    Leave,
    /// They chose the server at this place in the settings.
    Server(usize),
    /// They sign out of the server at this place.
    SignOut(usize),
    /// They link another one.
    AnotherServer,
    /// They chose the drives there.
    Drives,
    /// They chose there whether the downloads may use mobile data.
    MobileData,
    /// They chose the updates there.
    Updates,
    /// They chose there whether their history is kept.
    History,
    /// They want to erase it.
    EraseHistory,
    /// They want some music, as there is none.
    Fill,
    /// The page of the book at this place.
    Opened(usize),
    /// The chapters of this book are to be read in its files.
    Chapters(usize),
    /// The listener marked what is at this place among the readings, as heard or not.
    Marked(usize),
    /// They look for a podcast to add.
    FindPodcast,
    /// They add the one at this place among those that were found.
    AddPodcast(usize),
    /// They do not follow the one at this place any more.
    LeavePodcast(usize),
    /// A page of the music has another order, or leaves out something else.
    Looked,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum About {
    Played,
    Added,
    /// Those of the albums of the rows above.
    Artists,
    Downloaded,
    /// Episodes that came out since the listener follows their podcasts.
    New,
    Podcasts,
}

/// Cards side by side on the home, or on the page of the podcasts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub about: About,
    /// One at least.
    pub cards: Vec<Card>,
}

impl rows::Row for Row {
    fn count(&self) -> usize {
        self.cards.len()
    }

    fn is_like(&self, other: &Self) -> bool {
        self.about == other.about
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Listen,
    Shuffle,
    /// It copies the whole from the server, or undoes that.
    Download,
    /// It opens the options of the whole.
    More,
}

/// What the page of a book offers over its chapters.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BookAction {
    /// From where the listener is.
    Listen,
    /// From its start.
    Restart,
    /// As [`Action::Download`].
    Download,
    /// Tells that they heard it all, or takes that back.
    Mark,
}

/// What the page of a podcast offers over its episodes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PodcastAction {
    /// To the one to go on with, or else to the next one.
    Listen,
    /// Of its new episodes.
    Download,
    Leave,
}

/// A podcast that was found, and that the listener can add.
pub struct Suggested {
    pub suggestion: Suggestion,
    /// Has its cover.
    pub face: Track,
}

/// Where a book is read from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Start {
    Resume,
    Beginning,
    /// By its place in the book.
    Chapter(usize),
}

/// What has the focus on the page of an album or of a playlist.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Spot {
    Action(Action),
    /// By its place there.
    Song(usize),
}

impl From<Focus<Action>> for Spot {
    fn from(focus: Focus<Action>) -> Self {
        let action = Self::Action(focus.action());
        focus.held().map_or(action, Self::Song)
    }
}

/// What stands over a page of the menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Leaf {
    /// The focus is on one of the albums of the artist.
    Artist {
        artist: usize,
        focus: usize,
    },
    Songs {
        of: Of,
        focus: Focus<Action>,
    },
    /// The focus is on a chapter, or on what is over them.
    Book {
        book: usize,
        focus: Focus<BookAction>,
    },
    /// The focus is on an episode, or on what is over them.
    Podcast {
        podcast: usize,
        focus: Focus<PodcastAction>,
    },
    /// The podcasts that were found, and the one that has the focus.
    Suggestions {
        focus: usize,
    },
    /// The songs of an album that were downloaded.
    Kept,
}

/// Songs that are shown one under the other, by their place in the records.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Of {
    Album(usize),
    /// Its page has its albums.
    Genre(usize),
    Playlist(usize),
    /// All of them.
    Songs,
}

/// What a finger can touch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    /// An entry of the menu.
    Entry(Section),
    /// Over the music.
    Tab(Tab),
    Tool(Tool),
    /// An album of the home.
    Card {
        row: usize,
        column: usize,
    },
    /// A card of the grid that is seen.
    Cell(usize),
    /// On the page of an album or of a playlist.
    Spot(Spot),
    /// On the page of a book.
    BookAction(BookAction),
    /// On the page of a podcast.
    PodcastAction(PodcastAction),
    /// A letter of the search.
    Key(usize),
    Found {
        row: usize,
        column: usize,
    },
    /// One of the options, or a line of the panel.
    Choice(usize),
    /// A line of the downloads, or what it offers.
    Kept {
        place: usize,
        on_action: bool,
    },
    /// The only button of the page.
    Button,
    Setting(Setting),
}

/// Some music that has the focus, by its place in the records.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum On {
    Artist(usize),
    Album(usize),
    Genre(usize),
    Playlist(usize),
    Song(Of, usize),
    /// By its place among the readings.
    Episode(usize),
}

/// Where songs go among those that play.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rank {
    Next,
    Last,
}

pub struct Browsing {
    records: Records,
    books: Books,
    /// A song of each album that was played, the last first.
    played: Vec<String>,
    copies: Copies,
    /// The songs that were copied from the server, the last asked for first.
    downloaded: Vec<String>,
    plays: Plays,
    looks: Looks,
    /// How many times the listener changed them.
    looked: usize,
    /// What the pages of the music show, as they are looked through.
    orders: Orders,
    menu: Menu<Section>,
    rows: Rows<Row>,
    /// Those of the page of the podcasts.
    podcast_rows: Rows<Row>,
    suggested: Vec<Suggested>,
    /// The one of those that is being added.
    adding: Option<usize>,
    /// What has the focus in the grids of the pages, by its place in the records.
    book: usize,
    album: usize,
    artist: usize,
    song: usize,
    genre: usize,
    playlist: usize,
    tab: Tab,
    /// Where the focus is on the page of the music.
    zone: Zone,
    tool: Tool,
    panel: Option<Panel>,
    kept: Kept,
    search: Search,
    leaves: Vec<Leaf>,
    /// They stand over all the rest.
    options: Option<Options>,
    /// How many cards a line of a grid has.
    columns: usize,
    setting: Setting,
    servers: Vec<bool>,
    /// The settings have the drives too.
    offers_drives: bool,
    offers_mobile_data: bool,
    /// The listener has a say in whether their history is kept.
    offers_history: bool,
    offers_updates: bool,
    /// What the listener chose to play.
    chosen: Option<Queue<Track>>,
    /// The book that they chose, by its place.
    reading: Option<(usize, Start)>,
    /// What they chose to play after the song that plays.
    added: Option<(Rank, Vec<Track>)>,
    /// What they put in their list, or took out.
    listed: Option<(Track, bool)>,
    /// What they want of the downloads of these songs.
    asked: Option<(Deed, Vec<Song>)>,
    signs: Vec<Sign>,
}

impl Default for Browsing {
    fn default() -> Self {
        Self::new(Vec::new())
    }
}

impl Browsing {
    /// With a song of each album that was played, the last first.
    pub fn new(played: Vec<String>) -> Self {
        Self {
            records: Records::default(),
            books: Books::default(),
            played,
            copies: Copies::default(),
            downloaded: Vec::new(),
            plays: Plays::default(),
            looks: Looks::default(),
            looked: 0,
            orders: Orders::default(),
            menu: Menu::new(vec![Section::Settings, Section::Home]),
            rows: Rows::default(),
            podcast_rows: Rows::default(),
            suggested: Vec::new(),
            adding: None,
            book: 0,
            album: 0,
            artist: 0,
            song: 0,
            genre: 0,
            playlist: 0,
            tab: Tab::default(),
            zone: Zone::default(),
            tool: Tool::default(),
            panel: None,
            kept: Kept::default(),
            search: Search::default(),
            leaves: Vec::new(),
            options: None,
            columns: 1,
            setting: Setting::default(),
            servers: Vec::new(),
            offers_drives: false,
            offers_mobile_data: false,
            offers_updates: false,
            offers_history: false,
            chosen: None,
            reading: None,
            added: None,
            listed: None,
            asked: None,
            signs: Vec::new(),
        }
    }

    /// Remembers the books as these do. To call before there are any.
    pub fn open_books(&mut self, books: Books) {
        self.books = books;
    }

    /// Has what was heard before, and how the music was looked through. To call before
    /// there is any.
    pub fn open_music(&mut self, plays: Plays, looks: Looks) {
        self.plays = plays;
        self.looks = looks;
    }

    pub fn plays(&self) -> &Plays {
        &self.plays
    }

    /// The listener heard this song, which counts.
    pub fn count(&mut self, song: &Song, at: Timestamp) {
        self.plays.add(&song.id, at);
        self.sort();
    }

    pub fn forget_plays(&mut self) {
        self.plays = Plays::default();
        self.sort();
    }

    /// Keeps nothing of what was played from the server of this owner.
    pub fn forget_plays_of(&mut self, owner: &str) {
        self.plays.forget(owner);
        self.sort();
    }

    pub fn looks(&self) -> &Looks {
        &self.looks
    }

    /// How the page of the music is looked through, if it has several orders.
    pub fn look(&self) -> Option<&Look> {
        self.looks.of(self.tab)
    }

    /// Changes with the order of a page of the music, or with what it leaves out.
    pub fn looked(&self) -> usize {
        self.looked
    }

    pub fn panel(&self) -> Option<&Panel> {
        self.panel.as_ref()
    }

    /// The places in the records of what this page of the music shows.
    pub fn shown(&self, tab: Tab) -> &[usize] {
        self.orders.of(tab)
    }

    /// Those of the music, as the records call them.
    fn downloaded_songs(&self) -> HashSet<&str> {
        let songs = self.downloaded.iter();
        let songs = songs.filter_map(|song| self.records.find_twin(song).map(Track::song));
        let songs = songs.filter(|song| song.kind == library::Kind::Music);
        songs.map(|song| &*song.id).collect()
    }

    fn known<'a>(&'a self, downloaded: &'a HashSet<&'a str>) -> Known<'a> {
        Known {
            records: &self.records,
            plays: &self.plays,
            downloaded,
        }
    }

    /// Puts the pages of the music in the order that the listener chose. What takes the
    /// place of an item that is left out gets its focus.
    fn sort(&mut self) {
        let spots = Tab::ALL.map(|tab| (tab, Some(self.held_on(tab)), self.place_on(tab)));
        self.sort_around(spots);
    }

    /// The same, where each page had the focus on this item if it is still there, at this
    /// place.
    fn sort_around(&mut self, spots: [(Tab, Option<usize>, usize); 5]) {
        let downloaded = self.downloaded_songs();
        let known = self.known(&downloaded);
        let orders = Orders::new(&self.looks, known);
        let panel = self.panel.as_ref();
        let panel = panel.map(|panel| panel.renewed(&self.looks, known));
        self.orders = orders;
        self.panel = panel;
        for (tab, held, place) in spots {
            let shown = self.shown(tab);
            let nearest = || shown.get(place).or(shown.last()).copied();
            let held = held.filter(|held| shown.contains(held)).or_else(nearest);
            self.hold_on(tab, held.unwrap_or_default());
        }
    }

    fn open_panel(&mut self, sheet: Sheet) {
        let downloaded = self.downloaded_songs();
        let known = self.known(&downloaded);
        self.panel = Some(Panel::new(self.tab, sheet, &self.looks, known));
    }

    /// Goes back to the panel that this one came from, or to the page.
    fn leave_panel(&mut self) {
        let Some(panel) = self.panel.take() else {
            return;
        };
        if let Some(over) = panel.over() {
            self.open_panel(over);
            self.hold_facet(panel.sheet());
        }
    }

    /// Puts the focus on the line of the filter that led to this panel.
    fn hold_facet(&mut self, sheet: Sheet) {
        if let (Sheet::Values(facet), Some(panel)) = (sheet, &mut self.panel) {
            panel.lines.hold(Some(Chosen::Facet(facet)));
        }
    }

    fn choose_line(&mut self, line: Chosen) {
        let Some(panel) = self.panel.take() else {
            return;
        };
        let before = self.looks.clone();
        let next = panel.choose(line, &mut self.looks);
        if before != self.looks {
            self.sort();
            // What comes first now is what they look for.
            if let Some(&first) = self.shown(panel.tab()).first() {
                self.hold_on(panel.tab(), first);
            }
            self.looked += 1;
            self.signs.push(Sign::Looked);
        }
        let Some(next) = next else {
            return;
        };
        self.open_panel(next);
        if next == panel.sheet() {
            if let Some(panel) = &mut self.panel {
                panel.lines.hold(Some(line));
            }
        } else {
            self.hold_facet(panel.sheet());
        }
    }

    pub fn records(&self) -> &Records {
        &self.records
    }

    pub fn books(&self) -> &Books {
        &self.books
    }

    /// The chapters of a book were read in its files.
    pub fn learn_book(&mut self, id: String, book: Arc<Book>, is_whole: bool) {
        self.books.learn(id, book, is_whole);
        if let Some(Leaf::Book { book, mut focus }) = self.leaf() {
            focus.keep_within(&self.book_layout(book, &self.book_actions(book)));
            self.turn(Leaf::Book { book, focus });
        }
    }

    /// The listener is there in a book now.
    pub fn keep_book(&mut self, id: &str, bookmark: Bookmark) {
        self.books.keep(id, bookmark);
        self.arrange();
        self.keep_action();
    }

    /// An episode that is begun is not new any more, and its podcast may offer less.
    fn keep_action(&mut self) {
        if let Some(Leaf::Podcast { podcast, mut focus }) = self.leaf() {
            focus.keep_within(&self.podcast_layout(podcast, &self.podcast_actions(podcast)));
            self.turn(Leaf::Podcast { podcast, focus });
        }
    }

    /// A server tells where the listener stopped in its books.
    pub fn learn_stops(&mut self, stops: Vec<Stop>) {
        self.books.learn_stops(stops);
        self.books.follow_stops(&self.records);
        self.arrange();
    }

    /// The identifiers of the books where the listener went on, on another device.
    pub fn take_moved(&mut self) -> Vec<String> {
        self.books.take_moved()
    }

    pub fn section(&self) -> Section {
        *self.menu.page()
    }

    pub fn entry(&self) -> Option<Section> {
        self.menu.focus(false)
    }

    /// Those of what there is to play; none without anything.
    pub fn pages(&self) -> Vec<Section> {
        let records = &self.records;
        if records.albums().is_empty()
            && records.books().is_empty()
            && records.podcasts().is_empty()
        {
            return Vec::new();
        }
        let mut pages = vec![Section::Search, Section::Home];
        if !records.books().is_empty() {
            pages.push(Section::Books);
        }
        pages.push(Section::Podcasts);
        if !records.albums().is_empty() {
            pages.push(Section::Music);
        }
        if !self.kept.shelf().is_empty() {
            pages.push(Section::Downloads);
        }
        pages
    }

    /// What the page of the music can show.
    pub fn tabs(&self) -> Vec<Tab> {
        let mut tabs = vec![Tab::Albums, Tab::Songs];
        if !self.records.artists().is_empty() {
            tabs.insert(1, Tab::Artists);
        }
        if !self.records.genres().is_empty() {
            tabs.push(Tab::Genres);
        }
        if !self.records.playlists().is_empty() {
            tabs.push(Tab::Playlists);
        }
        tabs
    }

    pub fn tab(&self) -> Tab {
        self.tab
    }

    /// What can be done with the page of the music that is open.
    pub fn tools(&self) -> &'static [Tool] {
        match self.tab {
            Tab::Albums | Tab::Artists | Tab::Songs => &[Tool::Sort, Tool::Filter, Tool::Shuffle],
            Tab::Genres => &[Tool::Sort],
            Tab::Playlists => &[],
        }
    }

    /// Whether the tabs of the music have the focus.
    pub fn is_on_tabs(&self) -> bool {
        self.zone() == Some(Zone::Tabs)
    }

    /// The one that has the focus, over the music.
    pub fn tool(&self) -> Option<Tool> {
        (self.zone() == Some(Zone::Tools)).then_some(self.tool)
    }

    /// The part of the page of the music that has the focus.
    fn zone(&self) -> Option<Zone> {
        let is_there =
            self.section() == Section::Music && self.leaves.is_empty() && self.entry().is_none();
        is_there.then_some(self.zone)
    }

    /// All that the menu leads to.
    fn entries(&self) -> Vec<Section> {
        let mut entries = vec![Section::Settings];
        entries.extend(self.pages());
        if entries.len() == 1 {
            entries.extend([Section::Home, Section::Podcasts]);
        }
        entries
    }

    /// The rows of the home.
    pub fn rows(&self) -> &Rows<Row> {
        &self.rows
    }

    /// Those of a page that has some.
    pub fn rows_of(&self, section: Section) -> &Rows<Row> {
        match section {
            Section::Podcasts => &self.podcast_rows,
            _ => &self.rows,
        }
    }

    fn rows_mut(&mut self) -> &mut Rows<Row> {
        match self.section() {
            Section::Podcasts => &mut self.podcast_rows,
            _ => &mut self.rows,
        }
    }

    /// The podcasts that were found.
    pub fn suggested(&self) -> &[Suggested] {
        &self.suggested
    }

    /// Whether the one at this place is being added.
    pub fn is_adding(&self, place: usize) -> bool {
        self.adding == Some(place)
    }

    pub fn search(&self) -> &Search {
        &self.search
    }

    /// What was downloaded, or is to be.
    pub fn kept(&self) -> &Kept {
        &self.kept
    }

    /// Whether what has the focus acts again while A is held.
    pub fn repeats(&self) -> bool {
        self.section() == Section::Search
            && self.leaves.is_empty()
            && self.entry().is_none()
            && self.search.repeats()
    }

    /// The one that is seen; `None` for the page of the menu.
    pub fn leaf(&self) -> Option<Leaf> {
        self.leaves.last().copied()
    }

    /// How many pages stand over that of the menu.
    pub fn depth(&self) -> usize {
        self.leaves.len()
    }

    /// Where the focus is in the grid of the page of the menu, or gets back.
    pub fn grid_focus(&self) -> usize {
        self.grid().map_or(0, |(focus, _)| focus)
    }

    /// The same, and how many cards that grid has.
    fn grid(&self) -> Option<(usize, usize)> {
        match self.section() {
            Section::Books => Some((self.book, self.records.books().len())),
            Section::Music => Some((self.place_on(self.tab), self.shown(self.tab).len())),
            _ => None,
        }
    }

    /// Where the focus is among what this page of the music shows.
    fn place_on(&self, tab: Tab) -> usize {
        let held = self.held_on(tab);
        let place = self.shown(tab).iter().position(|it| *it == held);
        place.unwrap_or_default()
    }

    /// What has the focus there, by its place in the records.
    fn held_on(&self, tab: Tab) -> usize {
        match tab {
            Tab::Albums => self.album,
            Tab::Artists => self.artist,
            Tab::Songs => self.song,
            Tab::Genres => self.genre,
            Tab::Playlists => self.playlist,
        }
    }

    fn hold_on(&mut self, tab: Tab, held: usize) {
        match tab {
            Tab::Albums => self.album = held,
            Tab::Artists => self.artist = held,
            Tab::Songs => self.song = held,
            Tab::Genres => self.genre = held,
            Tab::Playlists => self.playlist = held,
        }
    }

    fn go_in_grid(&mut self, place: usize) {
        match self.section() {
            Section::Books => self.book = place,
            Section::Music => {
                if let Some(&held) = self.shown(self.tab).get(place) {
                    self.hold_on(self.tab, held);
                }
            }
            _ => {}
        }
        self.zone = Zone::Cards;
    }

    /// Opens what the focus is on in the grid of the page of the menu.
    fn open_in_grid(&mut self) {
        if self.section() == Section::Books {
            return self.open_book(self.book);
        }
        let Some(&held) = self.shown(self.tab).get(self.grid_focus()) else {
            return self.nudge(Button::Confirm);
        };
        match self.tab {
            Tab::Albums => self.open(Of::Album(held)),
            Tab::Artists => self.leaves.push(Leaf::Artist {
                artist: held,
                focus: 0,
            }),
            Tab::Songs => {
                let place = self.grid_focus();
                self.chosen = Some(Queue::new(self.shown_tracks(), place));
            }
            Tab::Genres => self.open(Of::Genre(held)),
            Tab::Playlists => self.open(Of::Playlist(held)),
        }
    }

    /// All the songs of what the page of the music shows, in its order.
    fn shown_tracks(&self) -> Vec<Track> {
        let records = &self.records;
        let of_albums = |albums: &[usize]| -> Vec<_> {
            let albums = albums.iter().map(|&it| songs_of(records, Of::Album(it)));
            albums.flatten().collect()
        };
        let shown = self.shown(self.tab);
        match self.tab {
            Tab::Albums => of_albums(shown),
            Tab::Artists => {
                let artists = shown.iter().filter_map(|&it| records.artists().get(it));
                artists.flat_map(|it| of_albums(&it.albums)).collect()
            }
            Tab::Songs => {
                let songs = shown.iter().filter_map(|&it| records.songs().get(it));
                songs.filter_map(|it| records.find(it)).cloned().collect()
            }
            Tab::Genres | Tab::Playlists => Vec::new(),
        }
    }

    /// The card that the home, or the page of the podcasts, tells about.
    pub fn featured(&self, section: Section) -> Option<Card> {
        let (row, column) = self.rows_of(section).focused()?;
        row.cards.get(column).copied()
    }

    /// What such a page tells about to a finger in an upright window, over the rows.
    pub fn lead(&self) -> Option<Card> {
        let rows = self.rows_of(self.section());
        rows.all().first()?.cards.first().copied()
    }

    /// The songs of an album, from the last one that was played.
    pub fn queue_from_last(&self, album: usize) -> Queue<Track> {
        let tracks = songs_of(&self.records, Of::Album(album));
        let place = |id: &String| tracks.iter().position(|it| it.song().id == *id);
        let last = self.played.iter().find_map(place);
        Queue::new(tracks, last.unwrap_or_default())
    }

    /// A song of each album that was played, the last first.
    pub fn played(&self) -> &[String] {
        &self.played
    }

    pub fn take_chosen(&mut self) -> Option<Queue<Track>> {
        self.chosen.take()
    }

    pub fn take_reading(&mut self) -> Option<(usize, Start)> {
        self.reading.take()
    }

    pub fn take_added(&mut self) -> Option<(Rank, Vec<Track>)> {
        self.added.take()
    }

    pub fn take_listed(&mut self) -> Option<(Track, bool)> {
        self.listed.take()
    }

    pub fn take_asked(&mut self) -> Option<(Deed, Vec<Song>)> {
        self.asked.take()
    }

    pub fn options(&self) -> Option<&Options> {
        self.options.as_ref()
    }

    /// Whether what has the focus has options.
    pub fn has_options(&self) -> bool {
        self.options.is_none() && self.panel.is_none() && self.subject().is_some()
    }

    pub fn take_signs(&mut self) -> Vec<Sign> {
        std::mem::take(&mut self.signs)
    }

    pub fn set_columns(&mut self, columns: usize) {
        self.columns = columns.max(1);
    }

    /// The window is higher than it is wide.
    pub fn set_upright(&mut self, is_upright: bool) {
        self.menu.is_upright = is_upright;
        self.search.is_upright = is_upright;
    }

    /// The keyboard of the system typed the whole of what is looked for.
    pub fn look_for(&mut self, text: &str) {
        if self.section() == Section::Search && self.is_page_seen() {
            self.menu.enter();
            self.search.retype(text, &self.records);
        }
    }

    /// Shows these records in place of the others, and leaves the focus where it
    /// is, as far as they have the same.
    pub fn renew(&mut self, records: Records) {
        let before = std::mem::replace(&mut self.records, records);
        let after = &self.records;
        let album = |place| after.album_as_in(&before, place);
        let artist = |place| after.artist_as_in(&before, place);
        let playlist = |place| after.playlist_as_in(&before, place);
        let book = |place| after.reading_as_in(&before, place);
        let podcast = |place| after.podcast_as_in(&before, place);
        let genre = |place| after.genre_as_in(&before, place);
        let song = before.songs().get(self.song).and_then(|song| {
            let held = after.song_as_in(&before, song)?;
            after.songs().iter().position(|it| it == held)
        });
        let spots = Tab::ALL.map(|tab| {
            let held = match tab {
                Tab::Albums => album(self.album),
                Tab::Artists => artist(self.artist),
                Tab::Songs => song,
                Tab::Genres => genre(self.genre),
                Tab::Playlists => playlist(self.playlist),
            };
            (tab, held, self.place_on(tab))
        });
        self.books.renew(after);
        self.book = book(self.book).unwrap_or_default();
        let card = |card: &Card| match *card {
            Card::Album(place) => album(place).map(Card::Album),
            Card::Book(place) => book(place).map(Card::Book),
            Card::Episode(place) => book(place).map(Card::Episode),
            Card::Podcast(place) => podcast(place).map(Card::Podcast),
            Card::Artist(place) => artist(place).map(Card::Artist),
            Card::FindPodcast => Some(Card::FindPodcast),
        };
        let kept = |cards: &[Card]| -> Vec<_> { cards.iter().filter_map(card).collect() };
        for all in [&mut self.rows, &mut self.podcast_rows] {
            let rows = all.all().iter().map(|row| Row {
                about: row.about,
                cards: kept(&row.cards),
            });
            all.renew(rows.collect(), |old, column, _| {
                Some(kept(&old.cards[..column]).len())
            });
        }
        let leaves = std::mem::take(&mut self.leaves).into_iter();
        self.leaves = leaves
            .map_while(|leaf| match leaf {
                Leaf::Artist { artist: it, focus } => {
                    let held = before.artists().get(it)?.albums.get(focus);
                    let held = held.and_then(|&held| album(held));
                    let artist = artist(it)?;
                    let mut albums = after.artists().get(artist)?.albums.iter();
                    let focus = albums.position(|&it| Some(it) == held);
                    Some(Leaf::Artist {
                        artist,
                        focus: focus.unwrap_or_default(),
                    })
                }
                Leaf::Songs { of: it, mut focus } => {
                    let of = match it {
                        Of::Album(it) => Of::Album(album(it)?),
                        Of::Genre(it) => Of::Genre(genre(it)?),
                        Of::Playlist(it) => Of::Playlist(playlist(it)?),
                        Of::Songs => Of::Songs,
                    };
                    if let (Of::Genre(before_it), Of::Genre(genre)) = (it, of) {
                        let held = before.genres().get(before_it)?.albums.get(focus.place());
                        let held = held.and_then(|&held| album(held));
                        let mut albums = after.genres().get(genre)?.albums.iter();
                        if let Some(place) = albums.position(|&it| Some(it) == held) {
                            focus.keep_place(place, count_of(after, of));
                        }
                    } else if let Some(song) = focus.held() {
                        let old = songs_of(&before, it);
                        let old = old.get(song)?;
                        let held = after.song_as_in(&before, &old.song().id);
                        let songs = songs_of(after, of);
                        let is_held = |place: &usize| {
                            let song = songs.get(*place).map(|it| &*it.song().id);
                            song.is_some() && song == held
                        };
                        // A playlist can have it twice.
                        let mut places = std::iter::once(song).chain(0..songs.len());
                        let nearest = song.min(songs.len().saturating_sub(1));
                        focus.point_at_held(places.find(is_held).unwrap_or(nearest));
                    }
                    focus.keep_within(&self.layout(of, &self.actions(of)));
                    Some(Leaf::Songs { of, focus })
                }
                Leaf::Book {
                    book: it,
                    mut focus,
                } => {
                    let book = book(it)?;
                    focus.keep_within(&self.book_layout(book, &self.book_actions(book)));
                    Some(Leaf::Book { book, focus })
                }
                Leaf::Podcast {
                    podcast: it,
                    mut focus,
                } => {
                    let place = podcast(it)?;
                    if let Some(old) = focus.held() {
                        let held = before.podcasts().get(it)?.episodes.get(old);
                        let held = held.and_then(|&held| book(held));
                        let mut episodes = after.podcasts().get(place)?.episodes.iter();
                        let held = episodes.position(|&it| Some(it) == held);
                        focus.point_at_held(held.unwrap_or(old));
                    }
                    focus.keep_within(&self.podcast_layout(place, &self.podcast_actions(place)));
                    Some(Leaf::Podcast {
                        podcast: place,
                        focus,
                    })
                }
                Leaf::Suggestions { .. } | Leaf::Kept => Some(leaf),
            })
            .collect();
        self.sort_around(spots);
        self.keep_to_entries();
        self.arrange();
        self.search.renew(self.offered(), &before, &self.records);
        self.options = self
            .options
            .take()
            .and_then(|old| self.renewed(&old, &before));
    }

    /// Tells how far the songs are, from these copies.
    pub fn follow(&mut self, copies: Copies) {
        self.copies = copies;
    }

    /// Goes home when the page of the menu is there no more.
    fn keep_to_entries(&mut self) {
        self.menu.renew(self.entries());
        self.menu.leave_page_that_is_gone();
        if !self.tabs().contains(&self.tab) {
            self.tab = Tab::default();
        }
        let is_music = self.section() == Section::Music;
        self.panel = self
            .panel
            .take()
            .filter(|it| is_music && it.tab() == self.tab);
    }

    /// These are all the downloads, the last asked for at the end.
    pub fn show_kept(&mut self, songs: Vec<Download>) {
        self.kept.show(songs);
        if self.kept.shelf().open_set().is_none() {
            self.leaves.retain(|leaf| *leaf != Leaf::Kept);
        }
        self.keep_to_entries();
    }

    /// These songs were copied, the last asked for first, and no other.
    pub fn show_downloaded(&mut self, songs: Vec<String>) {
        self.downloaded = songs;
        self.sort();
        self.arrange();
        self.search.offer(self.offered(), &self.records);
    }

    pub fn downloaded(&self) -> &[String] {
        &self.downloaded
    }

    /// The song was copied.
    pub fn is_downloaded(&self, song: &str) -> bool {
        self.copies.progress([song]) == Some(Progress::Done)
    }

    /// The same, about all those that the server has among these, one at least.
    pub fn are_downloaded<'a>(&self, tracks: impl IntoIterator<Item = &'a Track>) -> bool {
        self.progress(tracks) == Some(Progress::Done)
    }

    /// How far those that the server has among these are, together; `None` unless all
    /// were asked for.
    fn progress<'a>(&self, tracks: impl IntoIterator<Item = &'a Track>) -> Option<Progress> {
        self.copies.progress(of_server(tracks))
    }

    /// What can be done first to their downloads, if the server has some.
    fn deed_on(&self, tracks: &[Track]) -> Option<Deed> {
        of_server(tracks).next()?;
        Some(Deed::after(self.progress(tracks)))
    }

    /// All that can be done to them: what is here can go while the rest is not.
    fn deeds_on(&self, tracks: &[Track]) -> Vec<Deed> {
        let first = self.deed_on(tracks);
        let is_partly_here = of_server(tracks).any(|song| self.is_downloaded(song));
        let removal = is_partly_here.then_some(Deed::Remove);
        let removal = removal.filter(|_| first != removal);
        first.into_iter().chain(removal).collect()
    }

    /// The buttons of the page of these songs. Those of a genre have no order of their own.
    fn actions(&self, of: Of) -> Vec<Action> {
        let mut actions = match of {
            Of::Genre(_) => vec![Action::Shuffle, Action::More],
            _ => vec![Action::Listen, Action::Shuffle, Action::More],
        };
        if self.has_download(of) {
            actions.insert(1, Action::Download);
        }
        actions
    }

    /// The page of these songs, which are one under the other, or of the albums of a genre.
    fn layout<'a>(&self, of: Of, actions: &'a [Action]) -> Layout<'a, Action> {
        Layout {
            actions,
            held: count_of(&self.records, of),
            columns: match of {
                Of::Genre(_) => self.columns,
                _ => 1,
            },
            is_upright: self.menu.is_upright,
        }
    }

    /// The buttons of the page of a book.
    fn book_actions(&self, book: usize) -> Vec<BookAction> {
        let album = self.records.books().get(book);
        let is_started = album.is_some_and(|album| self.books.heard(album).is_some());
        let actions = [
            Some(BookAction::Listen),
            self.has_book_download(book).then_some(BookAction::Download),
            is_started.then_some(BookAction::Restart),
            Some(BookAction::Mark),
        ];
        actions.into_iter().flatten().collect()
    }

    /// The page of a book, whose chapters are one under the other.
    fn book_layout<'a>(&self, book: usize, actions: &'a [BookAction]) -> Layout<'a, BookAction> {
        let album = self.records.books().get(book);
        let known = album.and_then(|album| self.books.of(album));
        Layout {
            actions,
            held: known.map_or(0, |book| book.chapters().len()),
            columns: 1,
            is_upright: self.menu.is_upright,
        }
    }

    /// The buttons of the page of a podcast.
    fn podcast_actions(&self, podcast: usize) -> Vec<PodcastAction> {
        let mut actions = vec![PodcastAction::Listen, PodcastAction::Leave];
        if self.has_new_download(podcast) {
            actions.insert(1, PodcastAction::Download);
        }
        actions
    }

    /// The new episodes of a podcast, to copy.
    fn new_tracks(&self, podcast: usize) -> Vec<Track> {
        let new = self.new_episodes(podcast).into_iter();
        let new = new.filter_map(|place| self.records.readings().get(place));
        new.flat_map(|album| self.records.tracks_of(album))
            .collect()
    }

    pub fn has_new_download(&self, podcast: usize) -> bool {
        of_server(&self.new_tracks(podcast)).next().is_some()
    }

    /// How far they are, as [`Self::progress`].
    pub fn progress_of_new(&self, podcast: usize) -> Option<Progress> {
        self.progress(&self.new_tracks(podcast))
    }

    /// The page of a podcast, whose episodes are one under the other.
    fn podcast_layout<'a>(
        &self,
        podcast: usize,
        actions: &'a [PodcastAction],
    ) -> Layout<'a, PodcastAction> {
        let podcast = self.records.podcasts().get(podcast);
        Layout {
            actions,
            held: podcast.map_or(0, |it| it.episodes.len()),
            columns: 1,
            is_upright: self.menu.is_upright,
        }
    }

    /// The place among the readings of this episode of a podcast.
    fn episode_of(&self, podcast: usize, place: usize) -> Option<usize> {
        let podcast = self.records.podcasts().get(podcast)?;
        podcast.episodes.get(place).copied()
    }

    /// The episodes of a podcast that the listener has not begun, among those that came
    /// out since they follow it. Without any since, that is the first to listen to: the
    /// last one, or the start of a story.
    pub fn new_episodes(&self, podcast: usize) -> Vec<usize> {
        let Some(podcast) = self.records.podcasts().get(podcast) else {
            return Vec::new();
        };
        let episodes = &podcast.episodes;
        let first = if podcast.show.is_serial {
            episodes.last()
        } else {
            episodes.first()
        };
        let is_new = |place: &&usize| {
            let Some(album) = self.records.readings().get(**place) else {
                return false;
            };
            let published = album.songs.first().and_then(|it| it.published);
            let is_since = published.is_some_and(|it| it > podcast.show.followed);
            (is_since || Some(*place) == first) && self.books.bookmark(album).is_none()
        };
        episodes.iter().filter(is_new).copied().collect()
    }

    /// The episode of a podcast to listen to now: the last one that the listener is in, or
    /// else a new one, or the next one of a story.
    pub fn next_episode(&self, podcast: usize) -> Option<usize> {
        let it = self.records.podcasts().get(podcast)?;
        let mut under_way = self.books.under_way(&self.records).into_iter();
        let under_way = under_way.find(|place| it.episodes.contains(place));
        let is_unheard = |place: &&usize| {
            let album = self.records.readings().get(**place);
            album.is_some_and(|album| !self.books.is_finished(album))
        };
        let next = || {
            let mut episodes = it.episodes.iter();
            if it.show.is_serial {
                episodes.rfind(is_unheard)
            } else {
                episodes.find(is_unheard)
            }
        };
        let next = under_way.or_else(|| next().copied());
        next.or_else(|| it.episodes.first().copied())
    }

    /// Shows the podcasts that were found.
    pub fn suggest(&mut self, suggested: Vec<Suggested>) {
        self.suggested = suggested;
        self.adding = None;
        self.leaves
            .retain(|leaf| !matches!(leaf, Leaf::Suggestions { .. }));
        self.leaves.push(Leaf::Suggestions { focus: 0 });
    }

    /// The podcast at this address is not being added any more. False when it was not.
    pub fn end_adding(&mut self, address: &str) -> bool {
        let adding = self.adding.and_then(|place| self.suggested.get(place));
        let is_added = adding.is_some_and(|it| it.suggestion.address == address);
        if is_added {
            self.adding = None;
        }
        is_added
    }

    /// Opens the page of the podcast that has this shelf, once it is there. False before.
    pub fn show_podcast(&mut self, shelf: &str) -> bool {
        let mut podcasts = self.records.podcasts().iter();
        let Some(podcast) = podcasts.position(|it| it.show.shelf == shelf) else {
            return false;
        };
        self.adding = None;
        self.suggested.clear();
        self.leaves.clear();
        self.options = None;
        self.panel = None;
        self.menu.open(Section::Podcasts);
        self.open_podcast(podcast);
        true
    }

    fn open_podcast(&mut self, podcast: usize) {
        let focus = Focus::new(PodcastAction::Listen);
        self.leaves.push(Leaf::Podcast { podcast, focus });
    }

    /// Whether some of these songs can be copied.
    pub fn has_download(&self, of: Of) -> bool {
        of_server(&songs_of(&self.records, of)).next().is_some()
    }

    /// How far these songs are, as [`Self::progress`].
    pub fn progress_of(&self, of: Of) -> Option<Progress> {
        self.progress(&songs_of(&self.records, of))
    }

    fn tracks_of_book(&self, book: usize) -> Vec<Track> {
        let book = self.records.books().get(book);
        book.map_or_else(Vec::new, |book| self.records.tracks_of(book))
    }

    /// Whether some of the files of this book can be copied.
    pub fn has_book_download(&self, book: usize) -> bool {
        of_server(&self.tracks_of_book(book)).next().is_some()
    }

    /// How far they are, as [`Self::progress`].
    pub fn progress_of_book(&self, book: usize) -> Option<Progress> {
        self.progress(&self.tracks_of_book(book))
    }

    /// The downloads went on: what can be done to them may have changed.
    pub fn renew_options(&mut self) {
        let old = self.options.take();
        self.options = old.and_then(|old| self.renewed(&old, &self.records));
    }

    /// The options of what still has the focus, with the same one chosen.
    fn renewed(&self, old: &Options, before: &Records) -> Option<Options> {
        let mut new = self.options_of(self.subject()?)?;
        let held = &old.tracks.first()?.song().id;
        let held = self.records.song_as_in(before, held)?;
        let mut tracks = new.tracks.iter();
        let is_same = new.about == old.about && tracks.any(|it| it.song().id == held);
        new.choices.hold(old.choices.held());
        is_same.then_some(new)
    }

    /// The rows of the home, which the search shows before anything is typed.
    fn offered(&self) -> Vec<search::Row> {
        let rows = self.rows.all().iter().filter_map(|row| {
            let kind = match row.about {
                About::Played => Kind::Played,
                About::Added => Kind::Added,
                About::Artists | About::New | About::Podcasts => return None,
                About::Downloaded => Kind::Downloaded,
            };
            let albums = row.cards.iter().filter_map(|card| match card {
                Card::Album(place) => Some(*place),
                _ => None,
            });
            Some(search::Row::cards(kind, albums.collect()))
        });
        rows.collect()
    }

    /// This song plays: the home shows its album first among those played.
    pub fn remember(&mut self, song: &Track) {
        let id = &song.song().id;
        let album = self.records.album_of(id);
        let is_other = |it: &String| {
            let other = self.records.album_of(it);
            // One that is not here now has no album.
            it != id && (other.is_none() || other != album)
        };
        let others = self.played.iter().filter(|it| is_other(it)).cloned();
        let played = std::iter::once(id.clone()).chain(others);
        self.played = played.take(REMEMBERED).collect();
        self.arrange();
        self.search.offer(self.offered(), &self.records);
    }

    /// Makes the rows of the home, and leaves the focus on the same album, or on its
    /// neighbour once it is gone.
    fn arrange(&mut self) {
        let albums = |albums: Vec<usize>| albums.into_iter().map(Card::Album);
        let readings = self.books.under_way(&self.records).into_iter();
        let played = albums(self.records.played(&self.played));
        let played: Vec<_> = readings
            .map(|it| self.records.card_of_reading(it))
            .chain(played)
            .collect();
        let added = self.records.added().to_vec();
        let artists = self.records.artists_of(&[&played[..], &added].concat());
        let downloaded = self.records.cards_with(&self.downloaded);
        let new = self.all_new_episodes();
        let rows = [
            (About::Played, played),
            (About::New, new.clone()),
            (About::Added, added),
            (
                About::Artists,
                artists.into_iter().map(Card::Artist).collect(),
            ),
            (About::Downloaded, downloaded),
        ];
        let rows = rows.into_iter().filter(|(_, cards)| !cards.is_empty());
        let rows = rows.map(|(about, cards)| Row { about, cards }).collect();
        self.rows.renew(rows, |old, column, new| {
            nearest(&old.cards, column, &new.cards)
        });
        let podcasts = (0..self.records.podcasts().len()).map(Card::Podcast);
        let rows = [
            (About::New, new),
            (
                About::Podcasts,
                podcasts.chain([Card::FindPodcast]).collect(),
            ),
        ];
        let rows = rows.into_iter().filter(|(_, cards)| !cards.is_empty());
        let rows = rows.map(|(about, cards)| Row { about, cards }).collect();
        self.podcast_rows.renew(rows, |old, column, new| {
            nearest(&old.cards, column, &new.cards)
        });
    }

    /// Those of all the podcasts, the latest first.
    fn all_new_episodes(&self) -> Vec<Card> {
        let podcasts = 0..self.records.podcasts().len();
        let mut new: Vec<_> = podcasts.flat_map(|it| self.new_episodes(it)).collect();
        new.sort_by_key(|&place| {
            let song = self.records.readings()[place].songs.first();
            Reverse(song.and_then(|song| song.published))
        });
        let new = new.into_iter().take(ALBUMS_PER_ROW);
        new.map(Card::Episode).collect()
    }

    /// Puts the focus on what a finger touches. False when it is not there any more.
    pub fn point(&mut self, target: Target) -> bool {
        if let Some(panel) = &mut self.panel {
            return matches!(target, Target::Choice(place) if panel.lines.point(place));
        }
        if let Some(options) = &mut self.options {
            return matches!(target, Target::Choice(place) if options.choices.point(place));
        }
        match (target, self.leaf()) {
            (Target::Entry(entry), None) => return self.menu.point(entry),
            (Target::Tab(tab), None) if self.section() == Section::Music => {
                if !self.tabs().contains(&tab) {
                    return false;
                }
                self.tab = tab;
                self.zone = Zone::Tabs;
            }
            (Target::Tool(tool), None) if self.section() == Section::Music => {
                if !self.tools().contains(&tool) {
                    return false;
                }
                self.tool = tool;
                self.zone = Zone::Tools;
            }
            (Target::Card { row, column }, None)
                if matches!(self.section(), Section::Home | Section::Podcasts) =>
            {
                if !self.rows_mut().point(row, column) {
                    return false;
                }
            }
            (Target::Cell(focus), Some(Leaf::Artist { artist, .. })) => {
                let albums = self.records.artists().get(artist);
                if albums.is_none_or(|it| focus >= it.albums.len()) {
                    return false;
                }
                self.turn(Leaf::Artist { artist, focus });
            }
            (Target::Cell(place), None) => {
                if self.grid().is_none_or(|(_, count)| place >= count) {
                    return false;
                }
                self.go_in_grid(place);
            }
            (Target::Spot(spot), Some(Leaf::Songs { of, mut focus })) => {
                let is_there = match spot {
                    Spot::Song(song) => song < count_of(&self.records, of),
                    Spot::Action(action) => self.actions(of).contains(&action),
                };
                if !is_there {
                    return false;
                }
                match spot {
                    Spot::Song(song) => focus.point_at_held(song),
                    Spot::Action(action) => focus.point_at_action(action),
                }
                self.turn(Leaf::Songs { of, focus });
            }
            (Target::Spot(Spot::Song(chapter)), Some(Leaf::Book { book, mut focus })) => {
                if chapter >= self.book_layout(book, &[]).held {
                    return false;
                }
                focus.point_at_held(chapter);
                self.turn(Leaf::Book { book, focus });
            }
            (Target::Spot(Spot::Action(action)), Some(Leaf::Book { .. })) => {
                return match action {
                    Action::Listen => self.point(Target::BookAction(BookAction::Listen)),
                    Action::Download => self.point(Target::BookAction(BookAction::Download)),
                    Action::Shuffle | Action::More => false,
                };
            }
            (Target::BookAction(action), Some(Leaf::Book { book, mut focus })) => {
                if !self.book_actions(book).contains(&action) {
                    return false;
                }
                focus.point_at_action(action);
                self.turn(Leaf::Book { book, focus });
            }
            (Target::Cell(focus), Some(Leaf::Suggestions { .. })) => {
                if focus >= self.suggested.len() {
                    return false;
                }
                self.turn(Leaf::Suggestions { focus });
            }
            (Target::Spot(Spot::Song(episode)), Some(Leaf::Podcast { podcast, mut focus })) => {
                if self.episode_of(podcast, episode).is_none() {
                    return false;
                }
                focus.point_at_held(episode);
                self.turn(Leaf::Podcast { podcast, focus });
            }
            (Target::Spot(Spot::Action(action)), Some(Leaf::Podcast { .. })) => {
                return match action {
                    Action::Listen => self.point(Target::PodcastAction(PodcastAction::Listen)),
                    Action::Download => self.point(Target::PodcastAction(PodcastAction::Download)),
                    Action::Shuffle | Action::More => false,
                };
            }
            (Target::PodcastAction(action), Some(Leaf::Podcast { podcast, mut focus })) => {
                if !self.podcast_actions(podcast).contains(&action) {
                    return false;
                }
                focus.point_at_action(action);
                self.turn(Leaf::Podcast { podcast, focus });
            }
            (Target::Key(key), None) if self.section() == Section::Search => {
                if !self.search.point_at_key(key) {
                    return false;
                }
            }
            (Target::Found { row, column }, None) if self.section() == Section::Search => {
                if !self.search.point_at_found(row, column) {
                    return false;
                }
            }
            (Target::Kept { place, on_action }, None | Some(Leaf::Kept))
                if self.section() == Section::Downloads =>
            {
                if !self.kept.shelf_mut().point(place, on_action) {
                    return false;
                }
            }
            (Target::Button, None) if self.section() == Section::Home => {}
            (Target::Setting(setting), None) if self.section() == Section::Settings => {
                if !self.settings().any(|it| it == setting) {
                    return false;
                }
                self.setting = setting;
            }
            _ => return false,
        }
        self.menu.enter();
        true
    }

    pub fn press(&mut self, button: Button) {
        self.act(button, false);
    }

    /// The button is held down.
    pub fn repeat(&mut self, button: Button) {
        self.act(button, true);
    }

    fn act(&mut self, button: Button, repeats: bool) {
        if let Some(panel) = &mut self.panel {
            match panel.lines.press(button) {
                choices::Step::Done => {}
                choices::Step::Nowhere => self.nudge(button),
                choices::Step::Choose(line) => self.choose_line(line),
                choices::Step::Leave => self.leave_panel(),
            }
            return;
        }
        if let Some(options) = &mut self.options {
            match options.choices.press(button) {
                choices::Step::Done => {}
                choices::Step::Nowhere => self.nudge(button),
                choices::Step::Choose(choice) => self.choose(choice),
                choices::Step::Leave => self.options = None,
            }
            return;
        }
        if button == Button::Menu {
            self.open_options(button);
            return;
        }
        match (self.leaf(), self.entry()) {
            (Some(Leaf::Artist { artist, focus }), _) => {
                self.press_on_artist(artist, focus, button);
            }
            (Some(Leaf::Songs { of, focus }), _) => {
                self.press_on_songs(of, focus, button, repeats);
            }
            (Some(Leaf::Book { book, focus }), _) => {
                self.press_on_book(book, focus, button, repeats);
            }
            (Some(Leaf::Podcast { podcast, focus }), _) => {
                self.press_on_podcast(podcast, focus, button, repeats);
            }
            (Some(Leaf::Suggestions { focus }), _) => self.press_on_suggestions(focus, button),
            (Some(Leaf::Kept), _) => self.press_on_kept(button),
            (None, Some(_)) => self.press_in_menu(button),
            (None, None) => self.press_on_page(button),
        }
    }

    /// Whether nothing is over the home.
    pub fn is_home_seen(&self) -> bool {
        self.section() == Section::Home && self.is_page_seen()
    }

    /// Whether nothing is over the page of the menu.
    pub fn is_page_seen(&self) -> bool {
        self.leaves.is_empty() && self.options.is_none() && self.panel.is_none()
    }

    /// Whether nothing is over the settings.
    pub fn is_on_settings(&self) -> bool {
        self.section() == Section::Settings && self.is_page_seen()
    }

    /// The listener can be asked for the drives, among the settings.
    pub fn offer_drives(&mut self, offers_drives: bool) {
        self.offers_drives = offers_drives;
    }

    /// Whether the settings tell if the downloads may use mobile data.
    pub fn offer_mobile_data(&mut self, offers_mobile_data: bool) {
        self.offers_mobile_data = offers_mobile_data;
    }

    /// Whether the settings have the updates of the application.
    pub fn offer_updates(&mut self, offers_updates: bool) {
        self.offers_updates = offers_updates;
    }

    /// Whether the settings tell whether their history is kept.
    pub fn offer_history(&mut self, offers_history: bool) {
        self.offers_history = offers_history;
    }

    /// The settings have these servers, each with whether it refuses the listener.
    pub fn show_servers(&mut self, servers: Vec<bool>) {
        self.servers = servers;
        if let Setting::Server(place) | Setting::SignOut(place) = self.setting
            && !self.settings().any(|it| it == self.setting)
        {
            self.setting = match self.servers.get(place) {
                Some(_) => Setting::Server(place),
                None => Setting::AnotherServer,
            };
        }
    }

    /// What the settings have here, from the top to the bottom.
    fn settings(&self) -> impl Iterator<Item = Setting> {
        let drives = self.offers_drives.then_some(Setting::Drives);
        let mobile_data = self.offers_mobile_data.then_some(Setting::MobileData);
        let updates = self.offers_updates.then_some(Setting::Updates);
        let history = [Setting::History, Setting::EraseHistory]
            .map(|setting| self.offers_history.then_some(setting));
        let others = [Some(Setting::AnotherServer), drives, mobile_data, updates];
        let others = others.into_iter().chain(history).flatten();
        let servers = self.servers.iter().enumerate();
        let servers = servers.flat_map(|(place, is_refused)| {
            let sign_out = is_refused.then_some(Setting::SignOut(place));
            [Some(Setting::Server(place)), sign_out]
        });
        servers.flatten().chain(others)
    }

    /// The one that has the focus.
    pub fn setting(&self) -> Setting {
        self.setting
    }

    /// Shows the home, with nothing over it.
    pub fn go_home(&mut self) {
        self.leaves.clear();
        self.options = None;
        self.panel = None;
        self.adding = None;
        self.menu.open(Section::Home);
        self.rows.go_to_start();
        self.podcast_rows.go_to_start();
    }

    fn open_options(&mut self, button: Button) {
        self.options = self.subject().and_then(|it| self.options_of(it));
        if self.options.is_none() {
            self.nudge(button);
        }
    }

    /// What has the focus, if it is some music.
    fn subject(&self) -> Option<On> {
        match (self.leaf(), self.entry(), self.section()) {
            (Some(Leaf::Artist { artist, focus }), ..) => {
                let albums = &self.records.artists().get(artist)?.albums;
                albums.get(focus).copied().map(On::Album)
            }
            (Some(Leaf::Songs { of, focus }), ..) => Some(match (Spot::from(focus), of) {
                (Spot::Song(album), Of::Genre(genre)) => {
                    let albums = &self.records.genres().get(genre)?.albums;
                    On::Album(*albums.get(album)?)
                }
                (Spot::Song(song), _) => On::Song(of, song),
                (Spot::Action(_), Of::Genre(genre)) => On::Genre(genre),
                (Spot::Action(_), Of::Album(album)) => On::Album(album),
                (Spot::Action(_), Of::Playlist(playlist)) => On::Playlist(playlist),
                (Spot::Action(_), Of::Songs) => return None,
            }),
            (Some(Leaf::Podcast { podcast, focus }), ..) => {
                Some(On::Episode(self.episode_of(podcast, focus.held()?)?))
            }
            (Some(Leaf::Kept | Leaf::Book { .. } | Leaf::Suggestions { .. }), ..)
            | (None, Some(_), _)
            | (.., Section::Books | Section::Downloads | Section::Settings) => None,
            (.., section @ (Section::Home | Section::Podcasts)) => match self.featured(section)? {
                Card::Album(album) => Some(On::Album(album)),
                Card::Artist(artist) => Some(On::Artist(artist)),
                Card::Episode(episode) => Some(On::Episode(episode)),
                Card::Book(_) | Card::Podcast(_) | Card::FindPodcast => None,
            },
            (.., Section::Music) if self.zone != Zone::Cards => None,
            (.., Section::Music) => {
                let held = *self.shown(self.tab).get(self.grid_focus())?;
                Some(match self.tab {
                    Tab::Albums => On::Album(held),
                    Tab::Artists => On::Artist(held),
                    Tab::Songs => On::Song(Of::Songs, held),
                    Tab::Genres => On::Genre(held),
                    Tab::Playlists => On::Playlist(held),
                })
            }
            (.., Section::Search) => Some(match self.search.found()? {
                Hit::Artist(artist) => On::Artist(artist),
                Hit::Album(album) => On::Album(album),
                Hit::Episode(episode) => On::Episode(episode),
                Hit::Book(_) | Hit::Podcast(_) => return None,
                Hit::Song(album, song) => On::Song(Of::Album(album), song),
            }),
        }
    }

    fn options_of(&self, on: On) -> Option<Options> {
        let records = &self.records;
        let (about, title, tracks) = match on {
            On::Artist(place) => {
                let artist = records.artists().get(place)?;
                let albums = artist.albums.iter();
                let albums = albums.filter_map(|&album| records.albums().get(album));
                let tracks = albums.flat_map(|album| records.tracks_of(album));
                (Subject::Artist, Some(artist.name.clone()), tracks.collect())
            }
            On::Album(place) => {
                let title = records.albums().get(place)?.title.clone();
                (Subject::Album, title, songs_of(records, Of::Album(place)))
            }
            On::Genre(place) => {
                let name = records.genres().get(place)?.name.clone();
                (
                    Subject::Genre,
                    Some(name),
                    songs_of(records, Of::Genre(place)),
                )
            }
            On::Playlist(place) => {
                let title = records.playlists().get(place)?.title.clone();
                let tracks = songs_of(records, Of::Playlist(place));
                (Subject::Playlist, title, tracks)
            }
            On::Song(of, place) => {
                let mut songs = songs_of(records, of);
                let song = (place < songs.len()).then(|| songs.swap_remove(place))?;
                (Subject::Song, Some(song.song().title.clone()), vec![song])
            }
            On::Episode(place) => return self.options_of_episode(place),
        };
        let album = tracks
            .first()
            .and_then(|it| records.album_of(&it.song().id));
        let artist = album.and_then(|album| records.artist_of(album));
        let is_open = |album| {
            let mut leaves = self.leaves.iter();
            leaves.any(|leaf| matches!(leaf, Leaf::Songs { of, .. } if *of == Of::Album(album)))
        };
        let leads_to_album = about == Subject::Song && album.is_some_and(|it| !is_open(it));
        let leads_to_artist = matches!(about, Subject::Song | Subject::Album)
            && artist.is_some_and(|artist| !self.is_on_artist(artist));
        let is_in_list = tracks.first().is_some_and(|it| records.is_in_list(it));
        let list = (about == Subject::Song).then_some(Choice::List(!is_in_list));
        let deeds = self.deeds_on(&tracks).into_iter().map(Choice::Download);
        let ways = [
            leads_to_album.then_some(Choice::Album),
            leads_to_artist.then_some(Choice::Artist),
        ];
        let others = list.into_iter().chain(deeds);
        let others = others.chain(ways.into_iter().flatten());
        let options = Options::new(about, title, tracks, others);
        Some(options).filter(|options| !options.tracks.is_empty())
    }

    fn options_of_episode(&self, place: usize) -> Option<Options> {
        let album = self.records.readings().get(place)?;
        let tracks = self.records.tracks_of(album);
        let podcast = self.records.podcast_of(place);
        let is_open = |podcast| {
            let mut leaves = self.leaves.iter();
            leaves.any(|leaf| matches!(leaf, Leaf::Podcast { podcast: it, .. } if *it == podcast))
        };
        let leads = podcast.is_some_and(|podcast| !is_open(podcast));
        let deeds = self.deeds_on(&tracks).into_iter().map(Choice::Download);
        let mark = Choice::Mark(!self.books.is_finished(album));
        let others = deeds.chain([mark]);
        let others = others.chain(leads.then_some(Choice::Podcast));
        let options = Options::new(Subject::Episode, album.title.clone(), tracks, others);
        Some(options).filter(|options| !options.tracks.is_empty())
    }

    /// The listener heard all of what is at this place among the readings, or takes that
    /// back.
    fn mark(&mut self, reading: usize, is_finished: bool) {
        if let Some(album) = self.records.readings().get(reading) {
            self.books.mark(album, is_finished);
            self.signs.push(Sign::Marked(reading));
            self.arrange();
            self.keep_action();
        }
    }

    fn is_on_artist(&self, artist: usize) -> bool {
        let mut leaves = self.leaves.iter();
        leaves.any(|leaf| matches!(leaf, Leaf::Artist { artist: it, .. } if *it == artist))
    }

    fn choose(&mut self, choice: Choice) {
        let Some(options) = self.options.take() else {
            return;
        };
        // The records may have changed since they were opened.
        let album = || {
            let song = options.tracks.first()?;
            self.records.album_of(&song.song().id)
        };
        match choice {
            Choice::Next => self.added = Some((Rank::Next, options.tracks)),
            Choice::Queue => self.added = Some((Rank::Last, options.tracks)),
            Choice::List(is_in) => {
                self.listed = options.tracks.into_iter().next().map(|song| (song, is_in));
            }
            Choice::Download(deed) => self.asked = Some((deed, theirs(&options.tracks))),
            Choice::Mark(is_finished) => {
                let song = options.tracks.first();
                if let Some(place) = song.and_then(|it| self.records.reading_of(&it.song().id)) {
                    self.mark(place, is_finished);
                }
            }
            Choice::Podcast => {
                let song = options.tracks.first();
                let place = song.and_then(|it| self.records.reading_of(&it.song().id));
                match place.and_then(|place| self.records.podcast_of(place)) {
                    Some(podcast) => self.open_podcast(podcast),
                    None => self.nudge(Button::Confirm),
                }
            }
            Choice::Album => match album() {
                Some(album) => self.open(Of::Album(album)),
                None => self.nudge(Button::Confirm),
            },
            Choice::Artist => match album().and_then(|album| self.records.artist_of(album)) {
                Some(artist) => self.leaves.push(Leaf::Artist { artist, focus: 0 }),
                None => self.nudge(Button::Confirm),
            },
        }
    }

    fn press_on_settings(&mut self, button: Button) {
        match button {
            Button::Confirm => self.signs.push(match self.setting {
                Setting::Server(place) => Sign::Server(place),
                Setting::SignOut(place) => Sign::SignOut(place),
                Setting::AnotherServer => Sign::AnotherServer,
                Setting::Drives => Sign::Drives,
                Setting::MobileData => Sign::MobileData,
                Setting::Updates => Sign::Updates,
                Setting::History => Sign::History,
                Setting::EraseHistory => Sign::EraseHistory,
            }),
            Button::Up | Button::Down => {
                let settings: Vec<_> = self.settings().collect();
                match beside(&settings, &self.setting, button == Button::Down) {
                    Some(setting) => self.setting = setting,
                    None => self.leave_page(button),
                }
            }
            _ => self.nudge(button),
        }
    }

    fn press_in_menu(&mut self, button: Button) {
        match self.menu.press(button, false) {
            menu::Step::Moved | menu::Step::Home => {}
            menu::Step::Choose(section) => {
                self.menu.open(section);
                let first = self.settings().next();
                self.setting = first.unwrap_or_default();
                self.zone = Zone::Cards;
            }
            menu::Step::Leave => self.signs.push(Sign::Leave),
            menu::Step::Nowhere => self.nudge(button),
        }
    }

    /// Leaves the page by its top or its bottom, for the part of the menu that is
    /// there.
    fn leave_page(&mut self, button: Button) {
        if !self.menu.leave_page(button) {
            self.nudge(button);
        }
    }

    fn press_on_page(&mut self, button: Button) {
        match (button, self.section()) {
            (_, Section::Home) if self.pages().is_empty() => match button {
                Button::Back => self.signs.push(Sign::Leave),
                Button::Confirm => self.signs.push(Sign::Fill),
                _ => self.leave_page(button),
            },
            (Button::Back, section) => {
                self.menu.leave_page(button);
                if matches!(section, Section::Home | Section::Podcasts) {
                    self.rows_mut().go_to_start();
                }
            }
            (_, Section::Home | Section::Podcasts) => self.press_on_rows(button),
            (_, Section::Search) => self.press_on_search(button),
            (_, Section::Settings) => self.press_on_settings(button),
            (_, Section::Downloads) => self.press_on_kept(button),
            (_, Section::Books | Section::Music) => self.press_on_grid(button),
        }
    }

    /// The cards of the page, and what is over those of the music.
    fn press_on_grid(&mut self, button: Button) {
        match self.zone() {
            Some(Zone::Tabs) => return self.press_on_tabs(button),
            Some(Zone::Tools) => return self.press_on_tools(button),
            _ => {}
        }
        let Some((focus, count)) = self.grid() else {
            return;
        };
        let is_music = self.section() == Section::Music;
        // The songs are one under the other.
        let columns = if is_music && self.tab == Tab::Songs {
            1
        } else {
            self.columns
        };
        match (button, walk(focus, count, columns, button)) {
            (Button::Confirm, _) => self.open_in_grid(),
            (_, Some(place)) => self.go_in_grid(place),
            (Button::Up, None) if is_music => {
                if self.tools().is_empty() {
                    self.zone = Zone::Tabs;
                } else {
                    self.go_to_tools();
                }
            }
            _ => self.leave_page(button),
        }
    }

    /// The tools are under the tabs of an upright window, and beside them in another one,
    /// where they are still between the tabs and the cards: a tab opens as soon as it has
    /// the focus.
    fn press_on_tabs(&mut self, button: Button) {
        match button {
            Button::Left | Button::Right => {
                match beside(&self.tabs(), &self.tab, button == Button::Right) {
                    Some(tab) => self.tab = tab,
                    None => match self.tools().first() {
                        Some(&tool) if button == Button::Right && !self.menu.is_upright => {
                            self.tool = tool;
                            self.go_to_tools();
                        }
                        _ => self.nudge(button),
                    },
                }
            }
            Button::Down if self.menu.is_upright && !self.tools().is_empty() => {
                self.go_to_tools();
            }
            Button::Confirm | Button::Down => self.zone = Zone::Cards,
            _ => self.leave_page(button),
        }
    }

    /// The page that was seen before may have had more of them.
    fn go_to_tools(&mut self) {
        self.zone = Zone::Tools;
        if !self.tools().contains(&self.tool) {
            self.tool = Tool::default();
        }
    }

    fn press_on_tools(&mut self, button: Button) {
        match button {
            Button::Left | Button::Right => {
                match beside(self.tools(), &self.tool, button == Button::Right) {
                    Some(tool) => self.tool = tool,
                    None if button == Button::Left && !self.menu.is_upright => {
                        self.zone = Zone::Tabs;
                    }
                    None => self.nudge(button),
                }
            }
            Button::Up => self.zone = Zone::Tabs,
            Button::Down => self.zone = Zone::Cards,
            Button::Confirm => match self.tool {
                Tool::Sort => self.open_panel(Sheet::Sorting),
                Tool::Filter => self.open_panel(Sheet::Filter),
                Tool::Shuffle => {
                    let tracks = self.shown_tracks();
                    if tracks.is_empty() {
                        self.nudge(button);
                    } else {
                        self.chosen = Some(Queue::mixed(tracks, &mut rand::rng()));
                    }
                }
            },
            _ => self.leave_page(button),
        }
    }

    fn press_on_search(&mut self, button: Button) {
        match self.search.press(button, &self.records) {
            Found::Done => {}
            Found::Open(Hit::Artist(artist)) => {
                self.leaves.push(Leaf::Artist { artist, focus: 0 });
            }
            Found::Open(Hit::Album(album)) => self.open(Of::Album(album)),
            Found::Open(Hit::Book(book)) => self.open_book(book),
            Found::Open(Hit::Podcast(podcast)) => self.open_podcast(podcast),
            Found::Open(Hit::Episode(episode)) => self.reading = Some((episode, Start::Resume)),
            // The rest of its album comes after it.
            Found::Open(Hit::Song(album, song)) => {
                self.play(Of::Album(album), |tracks| Queue::new(tracks, song));
            }
            Found::Nowhere => self.leave_page(button),
        }
    }

    /// The list of all the downloads, or of those of an album over it.
    fn press_on_kept(&mut self, button: Button) {
        let shelf = self.kept.shelf_mut();
        match button {
            Button::Back => {
                shelf.back();
                self.leaves.pop();
            }
            Button::Confirm => self.choose_kept(),
            _ if shelf.press(button) => {}
            _ if self.leaf().is_none() => self.leave_page(button),
            _ => self.nudge(button),
        }
    }

    /// The book or the episode that the focus would open among what was downloaded.
    fn kept_reading(&self) -> Option<Card> {
        let shelf = self.kept.shelf();
        let line = shelf.lines().get(shelf.place())?;
        if shelf.on_action() {
            return None;
        }
        let place = self
            .records
            .reading_of(&self.kept.of(line).first()?.song.id)?;
        let card = self.records.card_of_reading(place);
        // Those of a podcast are one line, which opens on them.
        let is_alone = matches!((card, line), (Card::Book(_), _) | (_, Line::One(_)));
        is_alone.then_some(card)
    }

    fn choose_kept(&mut self) {
        if let Some(card) = self.kept_reading() {
            return self.open_card(card);
        }
        match self.kept.confirm() {
            Some(Wish::Play(songs, start)) => {
                let tracks = songs.iter().filter_map(|it| self.records.find(it));
                let tracks: Vec<_> = tracks.cloned().collect();
                if tracks.len() == songs.len() {
                    self.chosen = Some(Queue::new(tracks, start));
                }
            }
            Some(Wish::Discard(deed, song)) => self.asked = Some((deed, vec![*song])),
            None if self.leaf().is_none() && self.kept.shelf().open_set().is_some() => {
                self.leaves.push(Leaf::Kept);
            }
            None => self.nudge(Button::Confirm),
        }
    }

    fn press_on_rows(&mut self, button: Button) {
        if button == Button::Confirm
            && let Some(card) = self.featured(self.section())
        {
            self.open_card(card);
        } else if !self.rows_mut().press(button) {
            self.leave_page(button);
        }
    }

    /// Opens what a card shows. An episode has no page: it is listened to.
    pub fn open_card(&mut self, card: Card) {
        match card {
            Card::Album(album) => self.open(Of::Album(album)),
            Card::Book(book) => self.open_book(book),
            Card::Episode(episode) => self.reading = Some((episode, Start::Resume)),
            Card::Podcast(podcast) => self.open_podcast(podcast),
            Card::Artist(artist) => self.leaves.push(Leaf::Artist { artist, focus: 0 }),
            Card::FindPodcast => self.signs.push(Sign::FindPodcast),
        }
    }

    fn press_on_podcast(
        &mut self,
        podcast: usize,
        mut focus: Focus<PodcastAction>,
        button: Button,
        repeats: bool,
    ) {
        let actions = self.podcast_actions(podcast);
        match (button, focus.held()) {
            (Button::Back, _) => {
                self.leaves.pop();
            }
            (Button::Confirm, Some(place)) => {
                let episode = self.episode_of(podcast, place);
                self.reading = episode.map(|it| (it, Start::Resume));
            }
            (Button::Confirm, None) => match focus.action() {
                PodcastAction::Listen => match self.next_episode(podcast) {
                    Some(episode) => self.reading = Some((episode, Start::Resume)),
                    None => self.nudge(button),
                },
                PodcastAction::Download => self.ask_for(&self.new_tracks(podcast)),
                PodcastAction::Leave => self.signs.push(Sign::LeavePodcast(podcast)),
            },
            _ if focus.press(button, repeats, &self.podcast_layout(podcast, &actions)) => {
                self.turn(Leaf::Podcast { podcast, focus });
            }
            _ => self.nudge(button),
        }
    }

    fn press_on_suggestions(&mut self, focus: usize, button: Button) {
        match (button, walk(focus, self.suggested.len(), 1, button)) {
            (Button::Back, _) => {
                self.adding = None;
                self.leaves.pop();
            }
            (Button::Confirm, _) if self.adding.is_none() => {
                self.adding = Some(focus);
                self.signs.push(Sign::AddPodcast(focus));
            }
            (_, Some(focus)) => self.turn(Leaf::Suggestions { focus }),
            _ => self.nudge(button),
        }
    }

    fn press_on_artist(&mut self, artist: usize, focus: usize, button: Button) {
        let albums = self.records.artists().get(artist);
        let albums = albums.map_or(&[][..], |it| &it.albums);
        match button {
            Button::Back => {
                self.leaves.pop();
            }
            Button::Confirm => {
                if let Some(&album) = albums.get(focus) {
                    self.open(Of::Album(album));
                }
            }
            _ => match walk(focus, albums.len(), self.columns, button) {
                Some(focus) => self.turn(Leaf::Artist { artist, focus }),
                None => self.nudge(button),
            },
        }
    }

    fn press_on_songs(&mut self, of: Of, mut focus: Focus<Action>, button: Button, repeats: bool) {
        match (button, Spot::from(focus)) {
            (Button::Back, _) => {
                self.leaves.pop();
            }
            (Button::Confirm, Spot::Action(Action::Listen)) => {
                self.play(of, |tracks| Queue::new(tracks, 0));
            }
            (Button::Confirm, Spot::Action(Action::Shuffle)) => {
                self.play(of, |tracks| Queue::mixed(tracks, &mut rand::rng()));
            }
            (Button::Confirm, Spot::Action(Action::Download)) => {
                self.ask_for(&songs_of(&self.records, of));
            }
            (Button::Confirm, Spot::Action(Action::More)) => self.open_options(button),
            (Button::Confirm, Spot::Song(place)) if let Of::Genre(genre) = of => {
                let albums = self.records.genres().get(genre).map(|it| &it.albums);
                if let Some(&album) = albums.and_then(|albums| albums.get(place)) {
                    self.open(Of::Album(album));
                }
            }
            (Button::Confirm, Spot::Song(song)) => {
                self.play(of, |tracks| Queue::new(tracks, song));
            }
            _ => {
                if focus.press(button, repeats, &self.layout(of, &self.actions(of))) {
                    self.turn(Leaf::Songs { of, focus });
                } else {
                    self.nudge(button);
                }
            }
        }
    }

    /// Has these songs copied from the server, or that undone.
    fn ask_for(&mut self, tracks: &[Track]) {
        self.asked = self.deed_on(tracks).map(|deed| (deed, theirs(tracks)));
    }

    fn press_on_book(
        &mut self,
        book: usize,
        mut focus: Focus<BookAction>,
        button: Button,
        repeats: bool,
    ) {
        match (button, focus.held()) {
            (Button::Back, _) => {
                self.leaves.pop();
            }
            (Button::Confirm, Some(chapter)) => {
                self.reading = Some((book, Start::Chapter(chapter)));
            }
            (Button::Confirm, None) => match focus.action() {
                BookAction::Listen => self.reading = Some((book, Start::Resume)),
                BookAction::Restart => self.reading = Some((book, Start::Beginning)),
                BookAction::Download => self.ask_for(&self.tracks_of_book(book)),
                BookAction::Mark => {
                    if let Some(album) = self.records.books().get(book) {
                        let is_finished = self.books.is_finished(album);
                        self.mark(book, !is_finished);
                        let actions = self.book_actions(book);
                        if !actions.contains(&focus.action()) {
                            focus.point_at_action(BookAction::Mark);
                        }
                        self.turn(Leaf::Book { book, focus });
                    }
                }
            },
            _ => {
                let actions = self.book_actions(book);
                if focus.press(button, repeats, &self.book_layout(book, &actions)) {
                    self.turn(Leaf::Book { book, focus });
                } else {
                    self.nudge(button);
                }
            }
        }
    }

    /// Opens the page of a book, whose chapters are looked for if they are not known
    /// yet.
    fn open_book(&mut self, book: usize) {
        let focus = Focus::new(BookAction::Listen);
        self.leaves.push(Leaf::Book { book, focus });
        self.signs.push(Sign::Opened(book));
        if self.await_chapters(book) {
            self.signs.push(Sign::Chapters(book));
        }
    }

    /// Whether those of the book at this place are still to be looked for in its files.
    /// They are awaited from then on.
    pub fn await_chapters(&mut self, book: usize) -> bool {
        let album = self.records.readings().get(book);
        album.is_some_and(|album| self.books.await_chapters(album))
    }

    fn play(&mut self, of: Of, queue: impl FnOnce(Vec<Track>) -> Queue<Track>) {
        let tracks = songs_of(&self.records, of);
        if !tracks.is_empty() {
            self.chosen = Some(queue(tracks));
        }
    }

    fn open(&mut self, of: Of) {
        let focus = Focus::new(match of {
            Of::Genre(_) => Action::Shuffle,
            _ => Action::Listen,
        });
        self.leaves.push(Leaf::Songs { of, focus });
    }

    fn turn(&mut self, leaf: Leaf) {
        if let Some(last) = self.leaves.last_mut() {
            *last = leaf;
        }
    }

    fn nudge(&mut self, button: Button) {
        self.signs.push(Sign::Nudge(direction_of(button)));
    }
}

/// How many lines or cards their page has.
fn count_of(records: &Records, of: Of) -> usize {
    let count = match of {
        Of::Album(place) => records.albums().get(place).map(|it| it.songs.len()),
        Of::Genre(place) => records.genres().get(place).map(|it| it.albums.len()),
        Of::Playlist(place) => records.playlists().get(place).map(|it| it.tracks.len()),
        Of::Songs => Some(records.songs().len()),
    };
    count.unwrap_or_default()
}

fn of_server<'a>(tracks: impl IntoIterator<Item = &'a Track>) -> impl Iterator<Item = &'a str> {
    let theirs = tracks.into_iter().filter(|track| track.server().is_some());
    theirs.map(|track| &*track.song().id)
}

/// The songs that the server has among these.
fn theirs(tracks: &[Track]) -> Vec<Song> {
    let theirs = tracks.iter().filter(|track| track.server().is_some());
    theirs.map(|track| track.song().clone()).collect()
}

/// None once what had them is gone.
fn songs_of(records: &Records, of: Of) -> Vec<Track> {
    match of {
        Of::Album(place) => {
            let album = records.albums().get(place);
            album.map_or_else(Vec::new, |album| records.tracks_of(album))
        }
        Of::Genre(place) => {
            let genre = records.genres().get(place);
            let songs = genre.iter().flat_map(|it| &it.songs);
            let tracks = songs.filter_map(|song| records.find(song));
            tracks.cloned().collect()
        }
        Of::Playlist(place) => {
            let playlist = records.playlists().get(place);
            playlist.map_or_else(Vec::new, |it| it.tracks.clone())
        }
        Of::Songs => {
            let tracks = records.songs().iter().filter_map(|song| records.find(song));
            tracks.cloned().collect()
        }
    }
}

/// Where what was at this place is now, or else the nearest of what was after it, then
/// before it.
fn nearest<T: PartialEq>(before: &[T], place: usize, after: &[T]) -> Option<usize> {
    let (passed, others) = before.split_at(place.min(before.len()));
    let mut candidates = others.iter().chain(passed.iter().rev());
    candidates.find_map(|it| after.iter().position(|other| other == it))
}

/// Where a button leads in a grid of `count` cards.
fn walk(focus: usize, count: usize, columns: usize, button: Button) -> Option<usize> {
    let step = match button {
        Button::Up => Step::Up,
        Button::Down => Step::Down,
        Button::Left => Step::Left,
        Button::Right => Step::Right,
        Button::Previous => Step::Previous,
        Button::Next => Step::Next,
        _ => return None,
    };
    grid::walk(focus, count, columns, step)
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;
    use crate::noting::{Noting, song};
    use crate::records::{Followed, Shelf};
    use crate::track::Source;
    use crate::track::test::track;
    use bathynomos_audio_core::library::{Clue, Song};
    use bathynomos_audio_core::listing::Listing;
    use bathynomos_audio_core::server::feeds::Show;
    use jiff::Timestamp;

    /// Three artists: Ada has two albums, and the others one. Each has two songs.
    fn records(albums: &[(&str, &str)]) -> Records {
        let songs = albums
            .iter()
            .zip(2000..)
            .flat_map(|((artist, album), year)| {
                [1, 2].map(|number| {
                    track(Song {
                        year: Some(year),
                        id: format!("{album} {number}"),
                        title: format!("{album} {number}"),
                        artist: Some((*artist).into()),
                        album: Some((*album).into()),
                        track: Some(number),
                        ..Song::default()
                    })
                })
            });
        let clues = albums
            .iter()
            .map(|(_, album)| Clue::Song(format!("{album} 1")));
        Records::new(songs.collect(), &clues.collect::<Vec<_>>())
    }

    const ALL: [(&str, &str); 4] = [
        ("Ada", "Dawn"),
        ("Bo", "Moon"),
        ("Ada", "Night"),
        ("Cy", "Sea"),
    ];

    fn browsing() -> Browsing {
        let mut browsing = Browsing::default();
        browsing.set_columns(3);
        browsing.renew(records(&ALL));
        browsing
    }

    fn press(browsing: &mut Browsing, buttons: &[Button]) {
        for button in buttons {
            browsing.press(*button);
        }
    }

    /// The titles of the current song, and of those after it.
    fn chosen(browsing: &mut Browsing) -> Vec<String> {
        let queue = browsing.take_chosen().unwrap_or_default();
        let songs = queue.current().into_iter().chain(queue.upcoming());
        songs.map(|track| track.song().title.clone()).collect()
    }

    #[test]
    fn the_settings_have_the_drives_where_the_listener_can_be_asked() {
        let mut browsing = Browsing::default();
        let to_drives = [
            Button::Up,
            Button::Left,
            Button::Confirm,
            Button::Down,
            Button::Confirm,
        ];
        press(&mut browsing, &to_drives);
        let nowhere = Sign::Nudge(Some(Direction::Down));
        assert_eq!(browsing.take_signs(), [nowhere, Sign::AnotherServer]);

        let mut browsing = Browsing::default();
        browsing.offer_drives(true);
        press(&mut browsing, &to_drives);
        assert_eq!(browsing.take_signs(), [Sign::Drives]);
        press(&mut browsing, &[Button::Up, Button::Confirm]);
        assert_eq!(browsing.take_signs(), [Sign::AnotherServer]);
    }

    #[test]
    fn the_updates_come_last_in_the_settings() {
        let to_updates = [
            Button::Up,
            Button::Left,
            Button::Confirm,
            Button::Down,
            Button::Confirm,
        ];
        let mut browsing = Browsing::default();
        browsing.offer_updates(true);
        press(&mut browsing, &to_updates);
        assert_eq!(browsing.take_signs(), [Sign::Updates]);
        browsing.offer_mobile_data(true);
        press(&mut browsing, &[Button::Up, Button::Confirm]);
        assert_eq!(browsing.take_signs(), [Sign::MobileData]);

        let mut browsing = Browsing::default();
        browsing.offer_updates(true);
        browsing.offer_drives(true);
        press(&mut browsing, &to_updates);
        press(&mut browsing, &[Button::Down, Button::Confirm]);
        assert_eq!(browsing.take_signs(), [Sign::Drives, Sign::Updates]);
    }

    #[test]
    fn an_album_plays_from_its_start_or_from_a_song() {
        let mut browsing = browsing();
        press(&mut browsing, &[Button::Right, Button::Confirm]);
        assert_eq!(chosen(&mut browsing), [""; 0]);
        press(&mut browsing, &[Button::Confirm]);
        assert_eq!(chosen(&mut browsing), ["Moon 1", "Moon 2"]);
        press(
            &mut browsing,
            &[Button::Down, Button::Down, Button::Confirm],
        );
        assert_eq!(chosen(&mut browsing), ["Moon 2"]);
        press(&mut browsing, &[Button::Up, Button::Up, Button::Right]);
        press(&mut browsing, &[Button::Confirm]);
        let mut mixed = chosen(&mut browsing);
        mixed.sort_unstable();
        assert_eq!(mixed, ["Moon 1", "Moon 2"]);
        press(&mut browsing, &[Button::Back]);
        assert_eq!(browsing.leaf(), None);
        assert_eq!(browsing.take_signs(), []);
    }

    #[test]
    fn back_goes_to_the_menu_then_to_the_home_and_then_out() {
        let mut browsing = browsing();
        press(&mut browsing, &TO_ARTISTS);
        assert_eq!(
            (browsing.section(), browsing.tab(), browsing.entry()),
            (Section::Music, Tab::Artists, None)
        );
        press(&mut browsing, &[Button::Confirm, Button::Confirm]);
        assert!(matches!(browsing.leaf(), Some(Leaf::Songs { .. })));
        press(&mut browsing, &[Button::Back, Button::Back]);
        assert_eq!((browsing.leaf(), browsing.entry()), (None, None));
        press(&mut browsing, &[Button::Back]);
        assert_eq!(browsing.entry(), Some(Section::Music));
        press(&mut browsing, &[Button::Back]);
        assert_eq!(browsing.entry(), Some(Section::Home));
        assert_eq!(browsing.section(), Section::Home);
        assert_eq!(browsing.take_signs(), []);
        press(&mut browsing, &[Button::Back]);
        assert_eq!(browsing.take_signs(), [Sign::Leave]);
    }

    #[test]
    fn the_menu_is_above_the_first_line_of_a_grid() {
        let mut browsing = browsing();
        press(&mut browsing, &TO_ARTISTS[..4]);
        press(&mut browsing, &[Button::Right, Button::Down, Button::Down]);
        assert_eq!(browsing.grid_focus(), 3);
        let down = Sign::Nudge(direction_of(Button::Down));
        assert_eq!(browsing.take_signs(), [down]);
        press(&mut browsing, &[Button::Up, Button::Up]);
        assert_eq!(browsing.tool(), Some(Tool::Sort));
        press(&mut browsing, &[Button::Up]);
        assert!(browsing.is_on_tabs());
        press(&mut browsing, &[Button::Up]);
        assert_eq!(browsing.entry(), Some(Section::Music));
        press(&mut browsing, &[Button::Down, Button::Down]);
        assert_eq!((browsing.entry(), browsing.grid_focus()), (None, 0));
        assert!(!browsing.is_on_tabs());
    }

    /// From the home.
    const TO_ARTISTS: [Button; 8] = [
        Button::Up,
        Button::Right,
        Button::Right,
        Button::Confirm,
        Button::Up,
        Button::Up,
        Button::Right,
        Button::Down,
    ];

    #[test]
    fn all_the_songs_play_from_the_one_that_is_chosen() {
        let mut browsing = browsing();
        press(&mut browsing, &TO_ARTISTS);
        press(&mut browsing, &[Button::Up; 2]);
        press(&mut browsing, &[Button::Right, Button::Down]);
        assert_eq!(browsing.tab(), Tab::Songs);
        let songs = browsing.records().songs().to_vec();
        assert!(songs.is_sorted());
        // They are one under the other, however many cards a line has.
        press(&mut browsing, &[Button::Down, Button::Confirm]);
        assert_eq!(chosen(&mut browsing), songs[1..]);
        press(&mut browsing, &[Button::Menu]);
        assert_eq!(
            browsing.options().map(|options| options.about),
            Some(Subject::Song)
        );
    }

    /// The titles of the albums that the page shows, in its order.
    fn shown(browsing: &Browsing) -> Vec<&str> {
        let albums = browsing.records().albums();
        let shown = browsing.shown(Tab::Albums).iter();
        let titles = shown.filter_map(|&it| albums[it].title.as_deref());
        titles.collect()
    }

    /// The albums, with the focus on what sorts them.
    fn on_sort() -> Browsing {
        let mut browsing = browsing();
        press(&mut browsing, &TO_ARTISTS[..5]);
        assert_eq!(browsing.tool(), Some(Tool::Sort));
        browsing
    }

    #[test]
    fn the_albums_are_sorted_as_the_listener_chooses() {
        use Button::{Confirm, Down, Up};
        let mut browsing = on_sort();
        // The year is before the order.
        press(
            &mut browsing,
            &[Confirm, Down, Down, Down, Down, Down, Confirm],
        );
        assert!(browsing.panel().is_none());
        assert_eq!(shown(&browsing), ["Sea", "Night", "Moon", "Dawn"]);
        assert_eq!(browsing.take_signs(), [Sign::Looked]);
        // The focus goes to the first one, which opens.
        press(&mut browsing, &[Down, Confirm]);
        assert_eq!(chosen_album(&browsing), Some("Sea"));
        press(&mut browsing, &[Button::Back, Up, Confirm, Down, Confirm]);
        assert_eq!(shown(&browsing), ["Dawn", "Moon", "Night", "Sea"]);
        assert!(browsing.panel().is_some());
        press(&mut browsing, &[Button::Back]);
        assert!(browsing.panel().is_none() && browsing.leaf().is_none());
        // It stays as the music changes, with the focus on the same album.
        press(&mut browsing, &[Down, Button::Right]);
        browsing.renew(records(&[ALL[1], ALL[3]]));
        assert_eq!(shown(&browsing), ["Moon", "Sea"]);
        assert_eq!(browsing.grid_focus(), 0);
    }

    fn chosen_album(browsing: &Browsing) -> Option<&str> {
        match browsing.leaf()? {
            Leaf::Songs {
                of: Of::Album(album),
                ..
            } => browsing.records().albums()[album].title.as_deref(),
            _ => None,
        }
    }

    #[test]
    fn what_was_played_the_most_comes_first() {
        let mut browsing = on_sort();
        let heard = |browsing: &mut Browsing, id: &str, second| {
            let track = browsing.records().find(id).cloned();
            let at = Timestamp::from_second(second).unwrap_or_default();
            browsing.count(track.as_ref().unwrap_or(&track_of(id)).song(), at);
        };
        for (id, second) in [("Moon 1", 1), ("Moon 2", 2), ("Night 1", 3)] {
            heard(&mut browsing, id, second);
        }
        let sort_by = |browsing: &mut Browsing, steps: usize| {
            press(browsing, &[Button::Confirm]);
            press(browsing, &[Button::Up; 6]);
            press(browsing, &vec![Button::Down; steps]);
            press(browsing, &[Button::Confirm]);
        };
        sort_by(&mut browsing, 4);
        assert_eq!(shown(&browsing), ["Moon", "Night", "Dawn", "Sea"]);
        sort_by(&mut browsing, 3);
        assert_eq!(shown(&browsing), ["Night", "Moon", "Dawn", "Sea"]);
        browsing.forget_plays();
        assert_eq!(shown(&browsing), ["Dawn", "Moon", "Night", "Sea"]);
    }

    #[test]
    fn a_page_leaves_out_what_the_listener_does_not_look_for() {
        use Button::{Back, Confirm, Down, Right};
        let mut browsing = on_sort();
        // Among their decades, the artists: the first is Ada.
        press(
            &mut browsing,
            &[Right, Confirm, Down, Confirm, Down, Confirm],
        );
        assert_eq!(shown(&browsing), ["Dawn", "Night"]);
        let filter = browsing.look().map(|look| look.filter.clone());
        let artist = filter.and_then(|it| it.artist);
        assert_eq!(artist.as_deref(), Some("Ada"));
        // Then what was never played.
        let dawn = browsing.records().find("Dawn 1").cloned();
        if let Some(dawn) = dawn {
            browsing.count(dawn.song(), Timestamp::UNIX_EPOCH);
        }
        press(&mut browsing, &[Down, Confirm]);
        assert_eq!(shown(&browsing), ["Night"]);
        // What is mixed is what is shown.
        press(&mut browsing, &[Back, Right, Confirm]);
        let mut mixed = chosen(&mut browsing);
        mixed.sort_unstable();
        assert_eq!(mixed, ["Night 1", "Night 2"]);
        press(
            &mut browsing,
            &[Button::Left, Confirm, Down, Down, Down, Confirm],
        );
        assert_eq!(shown(&browsing).len(), 4);
    }

    #[test]
    fn a_page_without_anything_to_show_can_still_be_left() {
        use Button::{Back, Confirm, Down, Menu, Right, Up};
        let mut browsing = on_sort();
        for song in ALL.map(|(_, album)| format!("{album} 1")) {
            browsing.count(track_of(&song).song(), Timestamp::UNIX_EPOCH);
        }
        press(&mut browsing, &[Right, Confirm, Down, Down, Confirm, Back]);
        assert!(shown(&browsing).is_empty());
        press(&mut browsing, &[Down, Confirm, Menu]);
        assert!(browsing.leaf().is_none() && browsing.options().is_none());
        assert!(!browsing.has_options());
        press(&mut browsing, &[Up]);
        assert_eq!(browsing.tool(), Some(Tool::Filter));
    }

    #[test]
    fn a_genre_has_a_page_with_its_albums() {
        use Button::{Back, Confirm, Down, Right, Up};
        let song = |genre: &str, album: &str| {
            track(Song {
                id: album.into(),
                title: album.into(),
                album: Some(album.into()),
                genres: vec![genre.into()],
                ..Song::default()
            })
        };
        let jazz = || [song("Jazz", "Dawn"), song("Jazz", "Moon")];
        let mut browsing = Browsing::default();
        let folk = [song("Folk", "Sea")];
        browsing.renew(Records::new(jazz().into_iter().chain(folk).collect(), &[]));
        press(&mut browsing, &TO_ARTISTS[..3]);
        press(&mut browsing, &[Confirm, Up, Up, Right, Right, Down]);
        assert_eq!(browsing.tab(), Tab::Genres);
        // The one that has the most albums comes first.
        press(&mut browsing, &[Confirm, Confirm]);
        assert_eq!(chosen(&mut browsing).len(), 2);
        press(&mut browsing, &[Down, Down, Confirm]);
        assert_eq!(chosen_album(&browsing), Some("Moon"));
        press(&mut browsing, &[Back]);
        let genre = browsing.leaf();
        browsing.renew(Records::new(jazz().to_vec(), &[]));
        let Some(Leaf::Songs { of, focus }) = browsing.leaf() else {
            panic!("{genre:?} is closed");
        };
        assert_eq!((of, focus.held()), (Of::Genre(0), Some(1)));
    }

    #[test]
    fn the_focus_goes_to_what_takes_the_place_of_a_song_that_is_left_out() {
        let mut browsing = browsing();
        browsing.looks.choose_never_played(Tab::Songs);
        browsing.sort();
        let songs = browsing.shown(Tab::Songs).to_vec();
        browsing.hold_on(Tab::Songs, songs[1]);
        let id = browsing.records().songs()[songs[1]].clone();
        let song = browsing.records().find(&id).map(|it| it.song().clone());
        browsing.count(&song.unwrap_or_default(), Timestamp::UNIX_EPOCH);
        assert!(!browsing.shown(Tab::Songs).contains(&songs[1]));
        assert_eq!(browsing.held_on(Tab::Songs), songs[2]);
    }

    #[test]
    fn the_album_that_plays_comes_first() {
        let mut browsing = browsing();
        press(&mut browsing, &[Button::Right]);
        for song in ["Sea 1", "Dawn 1", "Dawn 2", "Sea 2"] {
            let track = browsing.records().tracks().find(|it| it.song().id == song);
            let track = track.cloned();
            browsing.remember(&track.unwrap_or_else(|| track_of(song)));
        }
        assert_eq!(browsing.played(), ["Sea 2", "Dawn 2"]);
        assert_eq!(browsing.rows().all()[0].about, About::Played);
        assert_eq!(browsing.rows().all()[0].cards, [3, 0].map(Card::Album));
        // The focus stays where it was.
        assert_eq!((browsing.rows().row(), browsing.rows().column(1)), (1, 1));
        press(&mut browsing, &[Button::Back, Button::Down]);
        assert_eq!(browsing.rows().row(), 0);
        // A drive is taken out: its songs are not forgotten.
        browsing.renew(records(&ALL[1..2]));
        let rows = browsing.rows().all().iter();
        assert!(rows.map(|row| row.about).eq([About::Added, About::Artists]));
        browsing.remember(&track_of("Moon 1"));
        assert_eq!(browsing.played(), ["Moon 1", "Sea 2", "Dawn 2"]);
    }

    fn track_of(id: &str) -> Track {
        track(Song {
            id: id.into(),
            ..Song::default()
        })
    }

    fn on_song(song: usize) -> Focus<Action> {
        let mut focus = Focus::new(Action::Listen);
        focus.point_at_held(song);
        focus
    }

    #[test]
    fn the_listener_stays_on_what_is_still_there() {
        let mut browsing = browsing();
        press(
            &mut browsing,
            &[Button::Right, Button::Right, Button::Confirm],
        );
        press(&mut browsing, &[Button::Down, Button::Down]);
        browsing.renew(records(&ALL[2..]));
        let focus = on_song(1);
        assert_eq!(
            browsing.leaf(),
            Some(Leaf::Songs {
                of: Of::Album(0),
                focus
            })
        );
        browsing.renew(records(&ALL[..2]));
        assert_eq!(browsing.leaf(), None);
        browsing.renew(Records::default());
        assert!(browsing.pages().is_empty() && browsing.rows().all().is_empty());
        press(&mut browsing, &[Button::Confirm, Button::Back]);
        assert_eq!(browsing.take_signs(), [Sign::Fill, Sign::Leave]);
        press(&mut browsing, &[Button::Up, Button::Left, Button::Confirm]);
        assert_eq!(browsing.section(), Section::Settings);
        press(&mut browsing, &[Button::Back, Button::Back]);
        assert_eq!(
            (browsing.section(), browsing.entry()),
            (Section::Home, Some(Section::Home))
        );
    }

    #[test]
    fn the_focus_stays_on_its_album_when_the_artist_has_a_new_one() {
        let mut browsing = browsing();
        browsing.renew(records(&ALL[..3]));
        press(&mut browsing, &TO_ARTISTS);
        press(&mut browsing, &[Button::Confirm]);
        let focus = |browsing: &Browsing| match browsing.leaf() {
            Some(Leaf::Artist { focus, .. }) => Some(focus),
            _ => None,
        };
        assert_eq!(focus(&browsing), Some(0));
        // The latest comes first.
        browsing.renew(records(&[ALL[0], ALL[1], ALL[2], ("Ada", "Tide")]));
        assert_eq!(focus(&browsing), Some(1));
    }

    #[test]
    fn a_song_that_is_found_plays_with_the_rest_of_its_album() {
        let mut browsing = browsing();
        press(&mut browsing, &[Button::Up, Button::Left, Button::Confirm]);
        assert_eq!(browsing.section(), Section::Search);
        // "m".
        press(
            &mut browsing,
            &[Button::Down, Button::Down, Button::Confirm],
        );
        press(&mut browsing, &[Button::Up; 3]);
        assert_eq!(browsing.entry(), None);
        press(&mut browsing, &[Button::Right, Button::Right]);
        press(&mut browsing, &[Button::Down, Button::Confirm]);
        assert_eq!(chosen(&mut browsing), ["Moon 1", "Moon 2"]);
        press(&mut browsing, &[Button::Up, Button::Confirm]);
        assert!(matches!(
            browsing.leaf(),
            Some(Leaf::Songs {
                of: Of::Album(1),
                ..
            })
        ));
        press(&mut browsing, &[Button::Back, Button::Left, Button::Up]);
        assert_eq!(browsing.entry(), Some(Section::Search));
    }

    #[test]
    fn a_playlist_plays_from_a_song_that_it_has_twice() {
        let song = |id: &str| track_of(id);
        let server = |playlists| Shelf {
            tracks: ["Dawn 1", "Dawn 2"].map(song).into(),
            playlists,
            ..Shelf::default()
        };
        let night = || Listing {
            id: Some("night".to_owned()),
            title: Some("Night".to_owned()),
            songs: ["Dawn 2", "Dawn 1", "Dawn 2"].map(str::to_owned).into(),
        };
        let mut browsing = Browsing::default();
        browsing.renew(Records::join(
            &Shelf::default(),
            &[&server(Vec::new())],
            &Followed::default(),
            &[],
        ));
        assert!(!browsing.tabs().contains(&Tab::Playlists));
        browsing.renew(Records::join(
            &Shelf::default(),
            &[&server(vec![night()])],
            &Followed::default(),
            &[],
        ));
        press(&mut browsing, &TO_ARTISTS[..4]);
        press(
            &mut browsing,
            &[Button::Up, Button::Up, Button::Right, Button::Right],
        );
        assert_eq!(browsing.tab(), Tab::Playlists);
        press(&mut browsing, &[Button::Confirm, Button::Confirm]);
        press(&mut browsing, &[Button::Down; 3]);
        let (of, focus) = (Of::Playlist(0), on_song(2));
        assert_eq!(browsing.leaf(), Some(Leaf::Songs { of, focus }));
        browsing.renew(Records::join(
            &Shelf::default(),
            &[&server(vec![night()])],
            &Followed::default(),
            &[],
        ));
        assert_eq!(browsing.leaf(), Some(Leaf::Songs { of, focus }));
        press(&mut browsing, &[Button::Up, Button::Confirm]);
        let queue = browsing.take_chosen().unwrap_or_default();
        let songs = queue.current().into_iter().chain(queue.upcoming());
        let songs: Vec<_> = songs.map(|track| &*track.song().id).collect();
        assert_eq!(songs, ["Dawn 1", "Dawn 2"]);
        // The server is left.
        browsing.renew(Records::default());
        assert_eq!((browsing.leaf(), browsing.section()), (None, Section::Home));
    }

    #[test]
    fn the_focus_stays_on_a_song_that_a_drive_brings_too() {
        let songs = |source: &str, titles: &[&str]| Shelf {
            tracks: Vec::from_iter(titles.iter().map(|title| {
                track(Song {
                    id: format!("{source} {title}"),
                    title: (*title).to_owned(),
                    album: Some("Dawn".to_owned()),
                    album_artist: Some("Ada".to_owned()),
                    ..Song::default()
                })
            })),
            ..Shelf::default()
        };
        let server = |titles: &[&str]| Shelf {
            playlists: vec![Listing {
                id: None,
                title: None,
                songs: titles.iter().map(|it| format!("server {it}")).collect(),
            }],
            ..songs("server", &["High", "Low", "Slack"])
        };
        let mut browsing = Browsing::default();
        let all = server(&["High", "Low", "Slack"]);
        browsing.renew(Records::join(
            &Shelf::default(),
            &[&all],
            &Followed::default(),
            &[],
        ));
        let of = Of::Playlist(0);
        let focus = on_song(1);
        browsing.leaves.push(Leaf::Songs { of, focus });
        browsing.renew(Records::join(
            &songs("drive", &["Low"]),
            &[&all],
            &Followed::default(),
            &[],
        ));
        assert_eq!(browsing.leaf(), Some(Leaf::Songs { of, focus }));
        browsing.renew(Records::join(
            &Shelf::default(),
            &[&all],
            &Followed::default(),
            &[],
        ));
        assert_eq!(browsing.leaf(), Some(Leaf::Songs { of, focus }));
        // The song is taken out of the list elsewhere.
        browsing.renew(Records::join(
            &Shelf::default(),
            &[&server(&["High"])],
            &Followed::default(),
            &[],
        ));
        let focus = on_song(0);
        assert_eq!(browsing.leaf(), Some(Leaf::Songs { of, focus }));
    }

    fn choices(browsing: &Browsing) -> Vec<Choice> {
        let options = browsing.options();
        options.map_or_else(Vec::new, |options| options.choices.all().to_vec())
    }

    #[test]
    fn an_album_is_put_in_the_queue_from_where_it_is() {
        let mut browsing = browsing();
        press(&mut browsing, &[Button::Menu]);
        let all = [Choice::Next, Choice::Queue, Choice::Artist];
        assert_eq!(choices(&browsing), all);
        press(&mut browsing, &[Button::Up]);
        assert_eq!(browsing.take_signs(), [Sign::Nudge(Some(Direction::Up))]);
        press(&mut browsing, &[Button::Down, Button::Confirm]);
        let (rank, tracks) = browsing.take_added().unwrap_or((Rank::Next, Vec::new()));
        assert_eq!((rank, tracks.len()), (Rank::Last, 2));
        assert!(browsing.options().is_none() && browsing.leaf().is_none());
        press(&mut browsing, &[Button::Menu, Button::Back]);
        assert!(browsing.options().is_none() && browsing.entry().is_none());
    }

    #[test]
    fn options_lead_to_the_pages_that_are_not_open() {
        let mut browsing = browsing();
        press(&mut browsing, &[Button::Menu, Button::Up]);
        press(
            &mut browsing,
            &[Button::Down, Button::Down, Button::Confirm],
        );
        assert!(matches!(browsing.leaf(), Some(Leaf::Artist { .. })));
        press(&mut browsing, &[Button::Menu]);
        assert_eq!(choices(&browsing), [Choice::Next, Choice::Queue]);
        press(
            &mut browsing,
            &[Button::Back, Button::Confirm, Button::Down],
        );
        press(&mut browsing, &[Button::Menu]);
        // Both the artist and the album are under it.
        let list = Choice::List(true);
        assert_eq!(choices(&browsing), [Choice::Next, Choice::Queue, list]);
        press(&mut browsing, &[Button::Confirm]);
        let (rank, tracks) = browsing.take_added().unwrap_or((Rank::Last, Vec::new()));
        assert_eq!((rank, tracks.len()), (Rank::Next, 1));
    }

    #[test]
    fn what_the_server_has_can_be_copied() {
        let server = Arc::new(Noting::default());
        let records = |tracks| Records::new(tracks, &[]);
        let mut browsing = Browsing::default();
        browsing.renew(records(vec![song(&server, "a")]));
        browsing.open(Of::Album(0));
        press(&mut browsing, &[Button::Right]);
        assert_eq!(browsing.leaf(), at(Action::Download));
        press(&mut browsing, &[Button::Confirm]);
        let asked = browsing
            .take_asked()
            .map(|(deed, tracks)| (deed, tracks.len()));
        assert_eq!(asked, Some((Deed::Start, 1)));

        // Under the main button, with the others.
        browsing.set_upright(true);
        press(&mut browsing, &[Button::Up]);
        assert_eq!(browsing.leaf(), at(Action::Listen));
        press(&mut browsing, &[Button::Down]);
        assert_eq!(browsing.leaf(), at(Action::Download));

        // A drive has it too.
        browsing.renew(records(vec![track_of("a")]));
        assert_eq!(browsing.leaf(), at(Action::Listen));
        press(&mut browsing, &[Button::Down, Button::Right]);
        assert_eq!(browsing.leaf(), at(Action::More));
        assert!(!browsing.point(Target::Spot(Spot::Action(Action::Download))));
    }

    #[test]
    fn a_button_that_is_gone_is_left_on_the_pages_under_the_one_that_is_seen() {
        let of_ada = |track: Track| Song {
            artist: Some("Ada".to_owned()),
            ..track.song().clone()
        };
        let server = song(&Arc::new(Noting::default()), "a");
        let source = Source::Server(Arc::new(Noting::default()), Copies::default(), None);
        let server = Track::new(of_ada(server), source);
        let mut browsing = Browsing::default();
        browsing.renew(Records::new(vec![server], &[]));
        browsing.open(Of::Album(0));
        press(&mut browsing, &[Button::Right, Button::Menu]);
        let place = choices(&browsing)
            .iter()
            .position(|it| *it == Choice::Artist);
        assert!(browsing.point(Target::Choice(place.unwrap_or_default())));
        press(&mut browsing, &[Button::Confirm]);
        assert!(matches!(browsing.leaf(), Some(Leaf::Artist { .. })));
        let drive = track(of_ada(track_of("a")));
        browsing.renew(Records::new(vec![drive], &[]));
        press(&mut browsing, &[Button::Back]);
        assert_eq!(browsing.leaf(), at(Action::Listen));
    }

    #[test]
    fn the_home_has_the_artists_of_its_albums() {
        let mut browsing = browsing();
        press(&mut browsing, &[Button::Down]);
        let row = &browsing.rows().all()[browsing.rows().row()];
        assert_eq!(row.about, About::Artists);
        let Some(Card::Artist(artist)) = browsing.featured(Section::Home) else {
            panic!("no artist has the focus");
        };
        press(&mut browsing, &[Button::Confirm]);
        assert_eq!(browsing.leaf(), Some(Leaf::Artist { artist, focus: 0 }));
        press(&mut browsing, &[Button::Back, Button::Menu]);
        assert_eq!(
            browsing.options().map(|options| options.about),
            Some(Subject::Artist)
        );
        // The search offers albums alone, and the focus stays on the same artist.
        let offered = browsing.offered();
        assert!(matches!(
            offered[..],
            [search::Row::Cards {
                kind: Kind::Added,
                ..
            }]
        ));
        press(&mut browsing, &[Button::Back]);
        let name = |browsing: &Browsing| match browsing.featured(Section::Home) {
            Some(Card::Artist(it)) => Some(browsing.records().artists()[it].name.clone()),
            _ => None,
        };
        let before = name(&browsing);
        browsing.renew(records(&ALL));
        assert!(before.is_some());
        assert_eq!(name(&browsing), before);
    }

    #[test]
    fn an_album_goes_on_from_the_last_song_that_was_played() {
        let mut browsing = browsing();
        let first = |browsing: &Browsing| {
            let queue = browsing.queue_from_last(0);
            queue.current().map(|track| track.song().id.clone())
        };
        assert_eq!(first(&browsing).as_deref(), Some("Dawn 1"));
        browsing.remember(&track_of("Dawn 2"));
        assert_eq!(browsing.lead(), Some(Card::Album(0)));
        assert_eq!(first(&browsing).as_deref(), Some("Dawn 2"));
    }

    #[test]
    fn the_focus_goes_to_the_neighbour_of_a_download_that_is_removed() {
        let mut browsing = browsing();
        let show = |browsing: &mut Browsing, albums: &[&str]| {
            let songs = albums.iter().map(|album| format!("{album} 1"));
            browsing.show_downloaded(songs.collect());
        };
        let focus = |browsing: &Browsing| {
            let row = &browsing.rows().all()[browsing.rows().row()];
            let Some(Card::Album(album)) = browsing.featured(Section::Home) else {
                panic!("no album has the focus");
            };
            let album = browsing.records().albums()[album].title.clone();
            (row.about, album.unwrap_or_default())
        };
        let downloaded = |album: &str| (About::Downloaded, album.to_owned());
        let point = |browsing: &mut Browsing| {
            let mut rows = browsing.rows().all().iter();
            let row = rows.position(|row| row.about == About::Downloaded);
            row.is_some_and(|row| browsing.point(Target::Card { row, column: 1 }))
        };
        browsing.remember(&track_of("Sea 1"));
        show(&mut browsing, &["Night", "Moon", "Dawn"]);
        assert!(point(&mut browsing));
        show(&mut browsing, &["Night", "Dawn"]);
        assert_eq!(focus(&browsing), downloaded("Dawn"));
        show(&mut browsing, &["Night"]);
        assert_eq!(focus(&browsing), downloaded("Night"));
        show(&mut browsing, &[]);
        assert_eq!(
            browsing.rows().all()[browsing.rows().row()].about,
            About::Artists
        );

        // Without the server, its songs are gone too.
        show(&mut browsing, &["Night", "Moon", "Dawn"]);
        assert!(point(&mut browsing));
        browsing.renew(records(&[ALL[0], ALL[2], ALL[3]]));
        assert_eq!(focus(&browsing), downloaded("Dawn"));
    }

    fn at(action: Action) -> Option<Leaf> {
        Some(Leaf::Songs {
            of: Of::Album(0),
            focus: Focus::new(action),
        })
    }

    #[test]
    fn what_is_not_music_has_no_options() {
        let mut browsing = browsing();
        press(&mut browsing, &[Button::Up]);
        assert!(!browsing.has_options());
        browsing.take_signs();
        press(&mut browsing, &[Button::Menu]);
        assert_eq!(browsing.take_signs(), [Sign::Nudge(None)]);
        browsing.renew(Records::default());
        assert!(!browsing.has_options());
    }

    #[test]
    fn options_follow_the_records() {
        let mut browsing = browsing();
        press(&mut browsing, &[Button::Menu, Button::Down]);
        browsing.renew(records(&ALL));
        assert_eq!(browsing.options().map(|it| it.choices.focus()), Some(1));
        browsing.renew(Records::default());
        assert!(browsing.options().is_none());
    }

    #[test]
    fn a_finger_only_chooses_what_is_there() {
        let mut browsing = browsing();
        let artists = Target::Tab(Tab::Artists);
        assert!(!browsing.point(artists));
        assert!(!browsing.point(Target::Entry(Section::Books)));
        assert!(!browsing.point(Target::Card { row: 0, column: 9 }));
        assert!(!browsing.point(Target::Cell(0)));
        assert!(browsing.point(Target::Entry(Section::Music)));
        press(&mut browsing, &[Button::Confirm]);
        assert!(!browsing.point(Target::Tab(Tab::Playlists)));
        assert!(browsing.point(artists));
        press(&mut browsing, &[Button::Confirm]);
        assert!(!browsing.point(Target::Cell(3)));
        assert!(browsing.point(Target::Cell(2)));
        press(&mut browsing, &[Button::Confirm]);
        // The menu is not seen any more.
        assert!(!browsing.point(artists));
        assert!(browsing.point(Target::Cell(0)));
        press(&mut browsing, &[Button::Confirm]);
        assert!(!browsing.point(Target::Spot(Spot::Song(2))));
        assert!(browsing.point(Target::Spot(Spot::Song(1))));
        press(&mut browsing, &[Button::Menu]);
        assert!(!browsing.point(Target::Spot(Spot::Song(0))));
        assert!(!browsing.point(Target::Choice(3)));
        assert!(browsing.point(Target::Choice(1)));
        press(&mut browsing, &[Button::Confirm]);
        assert_eq!(
            browsing.take_added().map(|(rank, _)| rank),
            Some(Rank::Last)
        );
    }

    #[test]
    fn the_last_button_of_an_album_opens_its_options() {
        let mut browsing = browsing();
        press(&mut browsing, &[Button::Confirm]);
        press(&mut browsing, &[Button::Right, Button::Right]);
        assert!(browsing.options().is_none());
        press(&mut browsing, &[Button::Confirm]);
        assert_eq!(
            browsing.options().map(|options| options.about),
            Some(Subject::Album)
        );
        assert!(browsing.take_chosen().is_none());
    }

    #[test]
    fn the_pages_are_under_what_they_show_in_an_upright_window() {
        let mut browsing = browsing();
        browsing.set_upright(true);
        press(&mut browsing, &[Button::Up]);
        assert_eq!(browsing.entry(), Some(Section::Search));
        press(&mut browsing, &[Button::Right]);
        assert_eq!(browsing.entry(), Some(Section::Search));
        press(&mut browsing, &[Button::Left]);
        assert_eq!(browsing.entry(), Some(Section::Settings));
        press(&mut browsing, &[Button::Down]);
        assert_eq!(browsing.entry(), None);
        press(&mut browsing, &[Button::Down, Button::Down]);
        assert_eq!(browsing.entry(), Some(Section::Home));
        press(&mut browsing, &[Button::Left, Button::Down]);
        assert_eq!(browsing.entry(), Some(Section::Home));
        press(
            &mut browsing,
            &[Button::Right, Button::Right, Button::Confirm],
        );
        assert_eq!(browsing.section(), Section::Music);
        press(&mut browsing, &[Button::Down, Button::Down]);
        assert_eq!(browsing.entry(), Some(Section::Music));
        press(&mut browsing, &[Button::Up]);
        assert_eq!((browsing.entry(), browsing.grid_focus()), (None, 3));
    }

    #[test]
    fn the_other_buttons_are_under_the_main_one_in_an_upright_window() {
        let mut browsing = browsing();
        browsing.set_upright(true);
        press(&mut browsing, &[Button::Confirm, Button::Right]);
        let spot = |browsing: &Browsing| match browsing.leaf() {
            Some(Leaf::Songs { focus, .. }) => Some(Spot::from(focus)),
            _ => None,
        };
        assert_eq!(spot(&browsing), Some(Spot::Action(Action::Listen)));
        press(&mut browsing, &[Button::Down, Button::Left]);
        assert_eq!(spot(&browsing), Some(Spot::Action(Action::Shuffle)));
        press(&mut browsing, &[Button::Right, Button::Down]);
        assert_eq!(spot(&browsing), Some(Spot::Song(0)));
        press(&mut browsing, &[Button::Up]);
        assert_eq!(spot(&browsing), Some(Spot::Action(Action::More)));
        press(&mut browsing, &[Button::Up]);
        assert_eq!(spot(&browsing), Some(Spot::Action(Action::Listen)));
    }

    /// A book of two files, beside an album.
    fn with_book() -> Browsing {
        let file = |id: &str| {
            track(Song {
                id: id.into(),
                kind: bathynomos_audio_core::library::Kind::Book,
                title: id.into(),
                album: Some("Reef".into()),
                length: Duration::from_secs(100),
                ..Song::default()
            })
        };
        let album = track(Song {
            id: "song".into(),
            album: Some("Tides".into()),
            ..Song::default()
        });
        let clue = Clue::Song("one".into());
        let mut browsing = Browsing::default();
        let tracks = vec![file("one"), file("two"), album];
        browsing.renew(Records::new(tracks, &[clue]));
        browsing
    }

    #[test]
    fn a_book_opens_from_the_home_and_is_read_from_a_chapter() {
        let mut browsing = with_book();
        assert_eq!(browsing.featured(Section::Home), Some(Card::Book(0)));
        press(&mut browsing, &[Button::Confirm]);
        assert!(matches!(browsing.leaf(), Some(Leaf::Book { book: 0, .. })));
        assert_eq!(browsing.take_signs(), [Sign::Opened(0), Sign::Chapters(0)]);
        press(&mut browsing, &[Button::Confirm]);
        assert_eq!(browsing.take_reading(), Some((0, Start::Resume)));
        press(
            &mut browsing,
            &[Button::Down, Button::Down, Button::Confirm],
        );
        assert_eq!(browsing.take_reading(), Some((0, Start::Chapter(1))));
        press(&mut browsing, &[Button::Back]);
        assert_eq!(browsing.leaf(), None);
    }

    #[test]
    fn a_book_is_marked_as_heard_and_back() {
        let mut browsing = with_book();
        press(&mut browsing, &[Button::Confirm, Button::Right]);
        for is_finished in [true, false] {
            press(&mut browsing, &[Button::Confirm]);
            let album = &browsing.records().books()[0];
            assert_eq!(browsing.books().is_finished(album), is_finished);
        }
    }

    #[test]
    fn a_finger_listens_to_a_book() {
        let mut browsing = with_book();
        press(&mut browsing, &[Button::Confirm, Button::Down]);
        assert!(browsing.point(Target::Spot(Spot::Action(Action::Listen))));
        press(&mut browsing, &[Button::Confirm]);
        assert_eq!(browsing.take_reading(), Some((0, Start::Resume)));
        // It is on a drive.
        assert!(!browsing.point(Target::Spot(Spot::Action(Action::Download))));
    }

    #[test]
    fn a_book_of_the_server_can_be_copied_and_opens_from_the_downloads() {
        let server = song(&Arc::new(Noting::default()), "a");
        let file = Song {
            kind: bathynomos_audio_core::library::Kind::Book,
            album: Some("Reef".into()),
            ..server.song().clone()
        };
        let source = Source::Server(Arc::new(Noting::default()), Copies::default(), None);
        let mut browsing = Browsing::default();
        browsing.renew(Records::new(vec![Track::new(file.clone(), source)], &[]));
        browsing.open_book(0);
        assert!(browsing.point(Target::Spot(Spot::Action(Action::Download))));
        press(&mut browsing, &[Button::Confirm]);
        assert_eq!(
            browsing.take_asked(),
            Some((Deed::Start, vec![file.clone()]))
        );

        press(&mut browsing, &[Button::Back]);
        browsing.show_kept(vec![Download {
            song: file,
            progress: Progress::Done,
            is_paused: false,
            size: None,
        }]);
        browsing.show_downloaded(vec!["a".to_owned()]);
        assert_eq!(browsing.featured(Section::Home), Some(Card::Book(0)));
        assert!(browsing.point(Target::Entry(Section::Downloads)));
        press(&mut browsing, &[Button::Confirm, Button::Confirm]);
        assert!(matches!(browsing.leaf(), Some(Leaf::Book { book: 0, .. })));
    }

    #[test]
    fn a_book_has_its_page_in_the_menu_and_the_search_finds_it() {
        let mut browsing = with_book();
        assert!(browsing.pages().contains(&Section::Books));
        assert!(browsing.point(Target::Entry(Section::Search)));
        press(&mut browsing, &[Button::Confirm]);
        browsing.look_for("reef");
        let row = browsing.search().rows().first();
        assert_eq!(row.and_then(|row| row.hit(0)), Some(Hit::Book(0)));
    }

    /// A podcast whose episodes came out on the days that these say after it was followed.
    fn podcast(is_serial: bool, days: &[i64]) -> Browsing {
        podcast_of(is_serial, days, track)
    }

    fn podcast_of(is_serial: bool, days: &[i64], track: impl Fn(Song) -> Track) -> Browsing {
        let day = |days: i64| Timestamp::from_second(days * 86_400).ok();
        let mut browsing = Browsing::default();
        browsing.renew(Records::join(
            &Shelf::default(),
            &[],
            &Followed {
                shows: vec![Show {
                    shelf: "podcasts/sea".to_owned(),
                    title: "Harbour".to_owned(),
                    author: None,
                    about: String::new(),
                    cover: None,
                    is_serial,
                    followed: Timestamp::UNIX_EPOCH,
                }],
                episodes: days
                    .iter()
                    .map(|&days| {
                        track(Song {
                            id: format!("podcasts/sea/{days}"),
                            title: format!("Day {days}"),
                            kind: library::Kind::Episode,
                            album: Some("Harbour".to_owned()),
                            shelf: "podcasts/sea".to_owned(),
                            published: day(days),
                            length: Duration::from_secs(600),
                            ..Song::default()
                        })
                    })
                    .collect(),
                ..Followed::default()
            },
            &[],
        ));
        browsing
    }

    fn titles(browsing: &Browsing, readings: impl IntoIterator<Item = usize>) -> Vec<String> {
        let all = browsing.records().readings();
        let titles = readings.into_iter().map(|it| all[it].title.clone());
        titles.map(Option::unwrap_or_default).collect()
    }

    #[test]
    fn what_came_out_since_a_podcast_is_followed_is_new_until_it_is_heard() {
        let mut browsing = podcast(false, &[-9, -2, 1, 3]);
        let new = browsing.new_episodes(0);
        assert_eq!(titles(&browsing, new.iter().copied()), ["Day 3", "Day 1"]);
        assert_eq!(browsing.next_episode(0), Some(new[0]));
        browsing.mark(new[0], true);
        assert_eq!(titles(&browsing, browsing.new_episodes(0)), ["Day 1"]);
        assert_eq!(titles(&browsing, browsing.next_episode(0)), ["Day 1"]);
        // Nothing came out since: there is still one to begin with.
        let browsing = podcast(false, &[-9, -2]);
        assert_eq!(titles(&browsing, browsing.new_episodes(0)), ["Day -2"]);
    }

    #[test]
    fn a_story_is_heard_from_its_start() {
        let mut browsing = podcast(true, &[-9, -5, -2]);
        assert_eq!(titles(&browsing, browsing.new_episodes(0)), ["Day -9"]);
        let first = browsing.next_episode(0).unwrap_or_default();
        browsing.mark(first, true);
        assert_eq!(titles(&browsing, browsing.next_episode(0)), ["Day -5"]);
    }

    #[test]
    fn an_episode_is_heard_from_its_card_and_leads_to_its_podcast() {
        let mut browsing = podcast(false, &[1, 3]);
        assert!(browsing.pages().contains(&Section::Podcasts));
        press(&mut browsing, &[Button::Confirm]);
        let latest = browsing.records().podcasts()[0].episodes[0];
        assert_eq!(browsing.take_reading(), Some((latest, Start::Resume)));
        press(&mut browsing, &[Button::Menu]);
        assert_eq!(choices(&browsing), [Choice::Mark(true), Choice::Podcast]);
        press(&mut browsing, &[Button::Down, Button::Confirm]);
        assert!(matches!(
            browsing.leaf(),
            Some(Leaf::Podcast { podcast: 0, .. })
        ));
        // It is there already.
        press(&mut browsing, &[Button::Down, Button::Menu]);
        assert_eq!(choices(&browsing), [Choice::Mark(true)]);
    }

    #[test]
    fn the_focus_stays_where_something_is_when_an_episode_goes() {
        let mut browsing = podcast(false, &[5, 4, 3, 2]);
        browsing.show_podcast("podcasts/sea");
        press(&mut browsing, &[Button::Down; 4]);
        let held = |browsing: &Browsing| match browsing.leaf() {
            Some(Leaf::Podcast { focus, .. }) => focus.held(),
            _ => None,
        };
        assert_eq!(held(&browsing), Some(3));
        // The feed keeps only the latest.
        let mut after = podcast(false, &[6, 5, 4, 3]);
        browsing.renew(std::mem::take(&mut after.records));
        assert_eq!(held(&browsing), Some(3));
    }

    #[test]
    fn the_focus_leaves_the_action_that_a_mark_takes_away() {
        let source = Source::Server(Arc::new(Noting::default()), Copies::default(), None);
        let of_server = |song| Track::new(song, source.clone());
        let mut browsing = podcast_of(false, &[1], of_server);
        browsing.show_podcast("podcasts/sea");
        press(&mut browsing, &[Button::Right]);
        let action = |browsing: &Browsing| match browsing.leaf() {
            Some(Leaf::Podcast { focus, .. }) => Some(focus.action()),
            _ => None,
        };
        assert_eq!(action(&browsing), Some(PodcastAction::Download));
        press(&mut browsing, &[Button::Down, Button::Menu]);
        let marks = choices(&browsing);
        let mark = marks.iter().position(|it| *it == Choice::Mark(true));
        press(&mut browsing, &vec![Button::Down; mark.unwrap_or_default()]);
        press(&mut browsing, &[Button::Confirm, Button::Up]);
        assert!(!browsing.has_new_download(0));
        assert_ne!(action(&browsing), Some(PodcastAction::Download));
    }

    #[test]
    fn a_podcast_is_added_and_left() {
        let mut browsing = podcast(false, &[1]);
        press(&mut browsing, &[Button::Up, Button::Right, Button::Confirm]);
        press(
            &mut browsing,
            &[Button::Down, Button::Right, Button::Confirm],
        );
        assert_eq!(browsing.take_signs().last(), Some(&Sign::FindPodcast));
        let suggested = ["One", "Two"].map(|title| Suggested {
            suggestion: Suggestion {
                address: title.to_lowercase(),
                title: title.to_owned(),
                author: None,
                cover: None,
            },
            face: track(Song::default()),
        });
        browsing.suggest(suggested.into());
        press(
            &mut browsing,
            &[Button::Down, Button::Confirm, Button::Confirm],
        );
        // Only one at a time.
        assert_eq!(
            browsing.take_signs(),
            [Sign::AddPodcast(1), Sign::Nudge(None)]
        );
        assert!(browsing.is_adding(1));
        assert!(!browsing.end_adding("one"));
        assert!(browsing.end_adding("two"));
        // That is told once.
        assert!(!browsing.end_adding("two"));
        assert!(!browsing.show_podcast("podcasts/land"));
        assert!(browsing.show_podcast("podcasts/sea"));
        press(&mut browsing, &[Button::Right, Button::Confirm]);
        assert_eq!(browsing.take_signs(), [Sign::LeavePodcast(0)]);
        browsing.renew(Records::default());
        assert_eq!(browsing.leaf(), None);
    }
}
