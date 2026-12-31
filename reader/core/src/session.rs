//! A run of the application, whatever shows it: the state, and the threads that work
//! for it.

use std::io;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

use bathynomos_design::text_entry::Input;
use bathynomos_kit::activity::{Item, ItemDetails, Journal, Kind};
use bathynomos_kit::bathynomos;
use bathynomos_kit::notes::Notes;
use bathynomos_kit::servers::{Account as _, Servers};
use jiff::tz::TimeZone;
use tracing::warn;

use crate::attention::{Attention, Now, Read};
use crate::gallery::{Gallery, Limits};
use crate::library::Library;
use crate::novel::Novels;
use crate::reading::Habit;
use crate::server::Account;
use crate::shelf::{self, Book};
use crate::state::{DRIVES, HistoryWish, News, Page, Preferences, State};
use crate::worker::{Kept, Tell, Workers};

/// How many spreads next to the one that is seen, the way the reader goes, are read
/// before they are asked for.
const AHEAD: usize = 3;

pub struct Session {
    pub state: State,
    started: Instant,
    library: Arc<Library>,
    novels: Arc<Novels>,
    /// What the threads need, until there is something to hear them.
    kept: Option<(Kept, Servers<Account>, Notes<Habit>)>,
    workers: Option<Workers>,
    gallery: Option<Arc<Gallery>>,
    /// How many pixels of the screen there are in each of the view.
    pub density: f64,
    /// That of the reader's clock.
    pub zone: TimeZone,
    journal: Journal,
    attention: Attention,
    /// What the gallery was told to prepare last.
    prepared: Option<(shelf::Key, Vec<(usize, u32)>)>,
}

impl Session {
    /// The preferences are those of a reader who chose nothing yet.
    pub fn open(kept: Kept, library: Arc<Library>, preferences: Preferences) -> io::Result<Self> {
        let servers = kept.servers();
        let preferences = kept
            .preferences()
            .unwrap_or_else(|error| {
                warn!(%error, "the settings have to be chosen again");
                None
            })
            .unwrap_or(preferences);
        let habits = kept.habits()?;
        let linked = servers.all().iter();
        let linked = linked.filter_map(|it| {
            let shelf = library.shelves().of_owner(&it.account.owner())?;
            Some((shelf, it.clone()))
        });
        let linked = linked.collect();
        let journal = Journal::open(kept.activity())?;
        let mut state = State::new(linked, preferences);
        if bathynomos::allows_history() {
            state.offer_history(journal.is_kept());
        }
        Ok(Self {
            state,
            journal,
            attention: Attention::default(),
            zone: TimeZone::system(),
            started: Instant::now(),
            novels: Arc::new(Novels::new(Arc::clone(library.shelves()), kept.counts())),
            library,
            kept: Some((kept, servers, habits)),
            workers: None,
            gallery: None,
            density: 1.0,
            prepared: None,
        })
    }

    /// Starts the threads, which end with this, and gives the pictures that
    /// they read. Only these directories are shown, if any, and else the drives.
    pub fn start(
        &mut self,
        directories: Vec<PathBuf>,
        limits: Limits,
        tell: Tell,
    ) -> io::Result<Arc<Gallery>> {
        let learn = Arc::clone(&tell);
        let gallery = Arc::new(Gallery::open(
            Arc::clone(self.library.shelves()),
            Arc::clone(&self.novels),
            limits,
            Box::new(move |book, page, size| {
                learn(News::Size(book, page, size));
            }),
        )?);
        self.gallery = Some(Arc::clone(&gallery));
        if let Some((kept, servers, habits)) = self.kept.take() {
            let library = Arc::clone(&self.library);
            let novels = Arc::clone(&self.novels);
            let tell = Arc::clone(&tell);
            self.workers = Some(Workers::start(
                library, novels, kept, servers, habits, tell,
            )?);
        }
        if directories.is_empty() {
            let drives = Arc::clone(&self.library.drives);
            let novels = Arc::clone(&self.novels);
            let follow = move |is_plugged| {
                novels.let_go(DRIVES);
                tell(News::Drives { is_plugged })
            };
            if let Err(error) = drives.follow(follow) {
                warn!(%error, "the drives are not shown");
            }
        } else {
            self.library.drives.show(&directories);
        }
        self.obey();
        Ok(gallery)
    }

    pub fn library(&self) -> &Library {
        &self.library
    }

    /// Gives the threads what the state asks for, once they are there.
    fn obey(&mut self) {
        match self.state.take_history_wish() {
            Some(HistoryWish::Keep(is_kept)) => self.journal.set_kept(is_kept),
            Some(HistoryWish::Erase) => self.journal.erase(),
            None => {}
        }
        if let Some(workers) = &self.workers {
            for order in self.state.take_orders() {
                workers.send(order);
            }
        }
        self.prepare();
        self.attend();
    }

    fn attend(&mut self) {
        let novel = self.state.novel().map(|novel| &novel.book);
        let book = novel.or_else(|| self.state.reading().map(|reading| &reading.book));
        let shelves = self.library.shelves();
        let item = |book: &Book| {
            let owner = shelves.owner(book.key.shelf);
            item(book, owner, self.state.about(book))
        };
        let read = self.attention.follow(book, item, Now::get());
        self.note(read);
    }

    /// Writes down the reading so far: the application may be ended, or the device
    /// turned off, before the book is closed. Time stops counting.
    pub fn set_down(&mut self) {
        let read = self.attention.set_down(Now::get());
        self.note(read);
    }

    /// The reader is back.
    pub fn pick_up(&mut self) {
        self.attention.pick_up(Now::get());
    }

    fn note(&self, read: Option<Read>) {
        if let Some(read) = read {
            let (spent, zone) = (read.spent, &self.zone);
            self.journal.record(read.item, spent, zone, read.details);
        }
    }

    /// Has the pages read that are seen and those that come next, before the view
    /// asks for them.
    fn prepare(&mut self) {
        let Some(gallery) = &self.gallery else {
            return;
        };
        let ahead = self.state.reading().map(|reading| {
            let pages = reading.ahead(AHEAD).into_iter();
            let pages = pages.map(|(page, width)| (page, (width * self.density).round() as u32));
            (reading.book.key.clone(), pages.collect())
        });
        if self.prepared != ahead {
            if let Some(reading) = self.state.reading()
                && let Some((book, pages)) = &ahead
            {
                let pages = pages.iter().map(|(page, _)| *page);
                let first = pages.min().filter(|_| reading.goes_back());
                let first = first.unwrap_or(reading.page());
                gallery.follow(book, first..reading.page_count());
            }
            gallery.prepare(ahead.clone());
            self.prepared = ahead;
        }
    }

    pub fn learn(&mut self, news: News) {
        if let Some(gallery) = &self.gallery {
            match &news {
                News::Drives { .. } => gallery.forget(DRIVES),
                News::Linked { replaced, .. } => {
                    replaced.iter().for_each(|shelf| gallery.forget(*shelf));
                }
                _ => {}
            }
        }
        self.state.learn(news);
        self.obey();
    }

    /// Changes the state, and has done what it asks for.
    pub fn act(&mut self, act: impl FnOnce(&mut State)) {
        act(&mut self.state);
        self.obey();
    }

    /// Gives what the reader does to the on-screen keyboard. False when it is not
    /// there.
    pub fn type_in(&mut self, input: Input) -> bool {
        let is_there = self.state.page() == Page::Asking;
        if is_there {
            let now = self.now_ms();
            self.act(|state| state.type_in(now, input));
        }
        is_there
    }

    /// Since the start.
    pub fn now_ms(&self) -> u64 {
        u64::try_from(self.started.elapsed().as_millis()).unwrap_or(u64::MAX)
    }
}

/// However the window closes.
impl Drop for Session {
    fn drop(&mut self) {
        self.set_down();
    }
}

/// What the activity knows a book by. `owner` is that of its server, if it is of
/// one.
fn item(book: &Book, owner: Option<String>, about: ItemDetails) -> Item {
    let title = match book.name.title.as_str() {
        "" => format!("{} {}", book.series_title, book.name.number),
        title => title.to_owned(),
    };
    let series = Some(book.series_title.clone()).filter(|series| !series.is_empty());
    Item {
        kind: Kind::Book,
        key: Item::key(&[owner.as_deref().unwrap_or_default(), &book.key.id]),
        title: title.trim().to_owned(),
        details: ItemDetails {
            series,
            // Those of a novel are where its places are counted, not on paper.
            pages: (!book.is_novel).then_some(book.pages),
            ..about
        },
    }
}
