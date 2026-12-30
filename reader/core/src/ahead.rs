//! The pages of the book that is read from a server, fetched long before they are
//! seen: a reader who turns short pages goes faster than they come. They are kept on
//! this device until the book is closed.

use std::collections::BTreeMap;
use std::io::{self, Read as _, Write as _};
use std::ops::Range;
use std::path::PathBuf;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};
use std::{fs, mem, thread};

use bathynomos_kit::network;
use tempfile::{NamedTempFile, TempPath};
use tracing::{debug, warn};

use crate::copies::Copies;
use crate::files;
use crate::shelf::{Error, Result, Shelf};

/// How many pages come at once: most of the time goes in waiting for the server.
const FETCHERS: usize = 3;
/// What they take on this device at most, in bytes.
const MOST: u64 = 256 << 20;
/// How long a server that did not give a page is let be: twice as long each time.
const REST: Duration = Duration::from_secs(5);
const LONGEST_REST: Duration = Duration::from_secs(5 * 60);
/// How often who waits for a page looks whether it is still wanted.
const LOOK_EVERY: Duration = Duration::from_millis(100);

/// The threads end with it, once each has given up the page that it fetches.
pub struct Ahead(Arc<Inner>);

struct Inner {
    server: Arc<dyn Shelf>,
    copies: Arc<Copies>,
    state: Mutex<State>,
    changed: Condvar,
}

#[derive(Default)]
struct State {
    reading: Option<Reading>,
    /// How many books were opened.
    openings: u64,
    has_fetchers: bool,
    is_over: bool,
}

struct Reading {
    book: String,
    /// Tells it from the same book opened before: a page that was on its way then is
    /// not one of this time.
    opening: u64,
    /// The page that is seen, or those before it when the reader goes back, and all
    /// those that follow.
    wanted: Range<usize>,
    pages: Pages,
    /// Those that the reader waits for: the others let them go first.
    awaited: Vec<usize>,
    /// Until when the server is let be, and how long that was.
    rest: Option<(Instant, Duration)>,
    /// What this device can keep, in bytes.
    most: u64,
    /// The size of the largest page, for the room of those that are coming.
    largest: u64,
}

type Pages = BTreeMap<usize, Page>;

enum Page {
    Coming,
    Here(Kept),
    /// The server does not give it.
    Left,
}

/// The file goes with it: only while the state is held, as another may take its place.
struct Kept {
    path: TempPath,
    length: u64,
}

impl State {
    fn of(&mut self, book: &str) -> Option<&mut Reading> {
        self.reading.as_mut().filter(|it| it.book == book)
    }

    fn at(&mut self, opening: u64) -> Option<&mut Reading> {
        self.reading.as_mut().filter(|it| it.opening == opening)
    }
}

impl Reading {
    fn weight(&self, coming: u64) -> u64 {
        let weights = self.pages.values().map(|page| match page {
            Page::Here(kept) => kept.length,
            Page::Coming => coming,
            Page::Left => 0,
        });
        weights.sum()
    }

    /// Whether another page has room beside all those that are on their way.
    fn has_room(&self) -> bool {
        self.weight(self.largest) < self.most
    }

    fn missing(&self) -> Option<usize> {
        let mut wanted = self.wanted.clone();
        wanted.find(|it| !self.pages.contains_key(it))
    }

    /// How long the server is still let be.
    fn resting(&self) -> Option<Duration> {
        let (until, _) = self.rest?;
        let left = until.checked_duration_since(Instant::now());
        left.filter(|left| !left.is_zero())
    }

    /// The next page to fetch, when it is time to.
    fn next(&self) -> Option<usize> {
        let is_resting = self.resting().is_some();
        // What costs by the byte is only fetched to be seen.
        let is_held = is_resting || !self.awaited.is_empty() || network::is_metered();
        self.missing().filter(|_| !is_held && self.has_room())
    }

    /// Takes away what was read the longest ago, then what will be seen the last, as
    /// long as they are in the place of what comes before.
    fn make_room(&mut self) {
        let missing = self.missing();
        while !self.has_room() {
            let is_here =
                |(index, page): (&usize, &Page)| matches!(page, Page::Here(_)).then_some(*index);
            let first = self.pages.iter().find_map(is_here);
            let last = self.pages.iter().rev().find_map(is_here);
            let first = first.filter(|it| *it < self.wanted.start);
            let last = last.filter(|it| missing.is_some_and(|missing| *it > missing));
            let Some(index) = first.or(last) else {
                break;
            };
            self.pages.remove(&index);
        }
    }

    /// Several pages may fail at once.
    fn rest(&mut self) {
        if self.resting().is_some() {
            return;
        }
        let before = self.rest.map(|(_, before)| before);
        let rest = before.map_or(REST, |before| (2 * before).min(LONGEST_REST));
        self.rest = Some((Instant::now() + rest, rest));
    }
}

impl Ahead {
    pub fn new(server: Arc<dyn Shelf>, copies: Arc<Copies>) -> Self {
        // What an application that was cut short left there.
        if let Err(error) = fs::remove_dir_all(copies.directory_of_pages())
            && error.kind() != io::ErrorKind::NotFound
        {
            warn!(%error, "older pages are left on this device");
        }
        Self(Arc::new(Inner {
            server,
            copies,
            state: Mutex::default(),
            changed: Condvar::new(),
        }))
    }

    /// The reader sees one of these pages of a book, and will want the others.
    pub fn follow(&self, book: &str, wanted: Range<usize>) {
        let mut state = self.0.lock();
        if state.is_over {
            return;
        }
        if let Some(reading) = state.of(book) {
            reading.wanted = wanted;
        } else {
            state.openings += 1;
            let opening = state.openings;
            state.reading = Some(Reading {
                book: book.to_owned(),
                opening,
                wanted,
                pages: Pages::new(),
                awaited: Vec::new(),
                rest: None,
                most: MOST,
                largest: 0,
            });
        }
        if !mem::replace(&mut state.has_fetchers, true) {
            for _ in 0..FETCHERS {
                let inner = Arc::clone(&self.0);
                let fetcher = thread::Builder::new().name("ahead".to_owned());
                if let Err(error) = fetcher.spawn(move || inner.fetch_all()) {
                    warn!(%error, "fewer pages are fetched ahead");
                }
            }
        }
        drop(state);
        self.0.changed.notify_all();
    }

    /// Forgets the pages of this book.
    pub fn close(&self, book: &str) {
        let mut state = self.0.lock();
        state.reading.take_if(|it| it.book == book);
        drop(state);
        self.0.changed.notify_all();
    }

    /// Forgets all, and fetches nothing any more.
    pub fn end(&self) {
        let mut state = self.0.lock();
        state.is_over = true;
        state.reading = None;
        drop(state);
        self.0.changed.notify_all();
    }

    /// A page for the reader, before all the others.
    pub fn page(&self, book: &str, index: usize, is_wanted: &dyn Fn() -> bool) -> Result<Vec<u8>> {
        self.0.page(book, index, is_wanted)
    }
}

impl Drop for Ahead {
    fn drop(&mut self) {
        self.end();
    }
}

impl Inner {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn wait<'a>(
        &self,
        state: MutexGuard<'a, State>,
        most: Option<Duration>,
    ) -> MutexGuard<'a, State> {
        match most {
            Some(most) => {
                let waited = self.changed.wait_timeout(state, most);
                waited.unwrap_or_else(PoisonError::into_inner).0
            }
            None => {
                let waited = self.changed.wait(state);
                waited.unwrap_or_else(PoisonError::into_inner)
            }
        }
    }

    fn page(&self, book: &str, index: usize, is_wanted: &dyn Fn() -> bool) -> Result<Vec<u8>> {
        let mut state = self.lock();
        let Some(reading) = state.of(book) else {
            drop(state);
            return self.server.page(book, index, is_wanted);
        };
        let opening = reading.opening;
        reading.awaited.push(index);
        self.changed.notify_all();
        let page = loop {
            if !is_wanted() {
                break Err(Error::Unwanted);
            }
            let Some(reading) = state.at(opening) else {
                drop(state);
                // Its copy may have become whole.
                let copied = self.copies.page(book, index);
                return copied.map_or_else(|| self.server.page(book, index, is_wanted), Ok);
            };
            match reading.pages.get(&index) {
                Some(Page::Coming) => state = self.wait(state, Some(LOOK_EVERY)),
                Some(Page::Here(kept)) => match fs::File::open(&kept.path) {
                    Ok(mut file) => {
                        drop(state);
                        let mut page = Vec::new();
                        let read = file.read_to_end(&mut page);
                        state = self.lock();
                        break read.map(|_| page).map_err(Error::from);
                    }
                    Err(error) => {
                        warn!(%error, "a page that came ahead is lost");
                        reading.pages.remove(&index);
                    }
                },
                // It is asked for even when it did not come a moment ago.
                Some(Page::Left) | None => {
                    reading.pages.insert(index, Page::Coming);
                    drop(state);
                    let page = self.fetch(book, opening, index, is_wanted);
                    state = self.lock();
                    break page;
                }
            }
        };
        if let Some(reading) = state.at(opening)
            && let Some(at) = reading.awaited.iter().position(|it| *it == index)
        {
            reading.awaited.swap_remove(at);
        }
        drop(state);
        self.changed.notify_all();
        page
    }

    /// Asks the server for a page that is said to be coming, and keeps it if it can.
    fn fetch(
        &self,
        book: &str,
        opening: u64,
        index: usize,
        is_wanted: &dyn Fn() -> bool,
    ) -> Result<Vec<u8>> {
        let page = self.ask(book, opening, index, is_wanted);
        let mut state = self.lock();
        if let Some(reading) = state.at(opening)
            && matches!(reading.pages.get(&index), Some(Page::Coming))
        {
            reading.pages.remove(&index);
        }
        drop(state);
        self.changed.notify_all();
        page
    }

    fn ask(
        &self,
        book: &str,
        opening: u64,
        index: usize,
        is_wanted: &dyn Fn() -> bool,
    ) -> Result<Vec<u8>> {
        let page = self.server.page(book, index, is_wanted)?;
        let length = page.len() as u64;
        let has_room = self.lock().at(opening).is_some_and(|reading| {
            (reading.rest, reading.largest) = (None, reading.largest.max(length));
            reading.weight(0) < reading.most
        });
        let written = has_room.then(|| self.write(&page));
        let mut state = self.lock();
        if let Some(reading) = state.at(opening)
            && let Some(written) = written
        {
            let place = self.copies.place_of_page(book, index);
            match written.and_then(|file| keep(file, place)) {
                Ok(path) => {
                    let kept = Kept { path, length };
                    reading.pages.insert(index, Page::Here(kept));
                }
                Err(error) => {
                    warn!(%error, "this device has no room for more pages");
                    reading.most = reading.weight(0);
                }
            }
        }
        Ok(page)
    }

    fn write(&self, page: &[u8]) -> io::Result<NamedTempFile> {
        let directory = self.copies.directory_of_pages();
        fs::create_dir_all(&directory)?;
        files::make_sure_of_room(&directory, page.len() as u64)?;
        let mut file = NamedTempFile::new_in(&directory)?;
        file.write_all(page)?;
        Ok(file)
    }

    /// Whether a page that is fetched ahead is still to come. It waits while the
    /// reader does, whose page has all of the network then.
    fn goes_on(&self, opening: u64, index: usize) -> bool {
        let mut state = self.lock();
        while let Some(reading) = state.at(opening) {
            if reading.awaited.contains(&index) {
                return true;
            }
            if !reading.wanted.contains(&index) || network::is_metered() {
                return false;
            }
            if reading.awaited.is_empty() {
                return true;
            }
            state = self.wait(state, Some(LOOK_EVERY));
        }
        false
    }

    fn fetch_all(&self) {
        let mut state = self.lock();
        while !state.is_over {
            let Some(reading) = &mut state.reading else {
                state = self.wait(state, None);
                continue;
            };
            reading.make_room();
            let Some(index) = reading.next() else {
                let rest = reading.resting();
                state = self.wait(state, rest);
                continue;
            };
            reading.pages.insert(index, Page::Coming);
            let (book, opening) = (reading.book.clone(), reading.opening);
            drop(state);
            let coming = self.copies.way.take();
            let page = self.fetch(&book, opening, index, &|| self.goes_on(opening, index));
            drop(coming);
            let Err(error) = page else {
                state = self.lock();
                continue;
            };
            let is_passing = error.is_passing(&*self.server);
            state = self.lock();
            let Some(reading) = state.at(opening) else {
                continue;
            };
            if is_passing {
                reading.rest();
            } else if !matches!(error, Error::Unwanted) {
                debug!(%error, index, "a page does not come ahead");
                reading.pages.entry(index).or_insert(Page::Left);
            }
        }
    }
}

fn keep(file: NamedTempFile, place: PathBuf) -> io::Result<TempPath> {
    file.persist(&place)?;
    TempPath::try_from_path(place)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn here(length: u64) -> io::Result<Page> {
        let path = NamedTempFile::new()?.into_temp_path();
        Ok(Page::Here(Kept { path, length }))
    }

    #[test]
    fn what_was_read_then_what_is_far_leaves_its_room() -> io::Result<()> {
        // Until Android tells, nothing is taken to be free.
        network::tell(false);
        let mut reading = Reading {
            book: "book".to_owned(),
            opening: 1,
            wanted: 4..20,
            pages: Pages::new(),
            awaited: Vec::new(),
            rest: None,
            most: 40,
            largest: 10,
        };
        for index in 3..7 {
            reading.pages.insert(index, here(10)?);
        }
        assert_eq!(reading.next(), None);
        reading.make_room();
        assert!(!reading.pages.contains_key(&3));
        assert_eq!(reading.next(), Some(7));
        // One that is coming has its room.
        reading.pages.insert(7, Page::Coming);
        assert_eq!(reading.next(), None);
        reading.pages.insert(7, here(10)?);
        // Nothing is in the place of a page that comes before it.
        reading.make_room();
        assert_eq!((reading.pages.len(), reading.next()), (4, None));

        // The reader went back.
        reading.wanted = 1..20;
        reading.make_room();
        assert!(reading.pages.contains_key(&6) && !reading.pages.contains_key(&7));
        assert_eq!(reading.next(), Some(1));
        // Whose page comes before all the others.
        reading.awaited.push(12);
        assert_eq!(reading.next(), None);

        // Those that fail together are one failure.
        (0..3).for_each(|_| reading.rest());
        assert_eq!(reading.rest.map(|(_, rest)| rest), Some(REST));
        Ok(())
    }
}
