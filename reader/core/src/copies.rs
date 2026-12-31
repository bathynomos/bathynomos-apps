//! The books of a server that are kept on this device, to be read without it.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::{self, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::thread;

use bathynomos_kit::downloads::{Progress as Going, Underway};
use bathynomos_kit::notes::Notes;
use serde::{Deserialize, Serialize};
use tracing::warn;
use uuid::Uuid;

use crate::archive::Source;
use crate::files;
use crate::naming::{self, Name};
use crate::shelf::{
    self, Book, Cover, Details, Error, Flow, Key, Kind, Mark, Pages, Progress, Result, Series,
    ShelfId,
};
use crate::way::Way;

const NOTES: &str = "series.json";
const COVER: &str = "cover";
/// What tells about the pages of a book, beside them.
const PAGES: &str = "pages.json";
/// The file of a novel.
const NOVEL: &str = "novel.epub";
/// How much room must be gained before the copies go on by themselves, in bytes.
const GAIN: u64 = 1 << 26;

/// How far a book is copied.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Copy {
    /// It will be, once the server answers or the others are there.
    Waiting,
    /// It will be, once there is a network that the reader lets it use.
    WaitingForWifi,
    /// So many of its pages are there, and how many it has.
    Part(usize, usize),
    /// The reader had it wait. So many of its pages were there, of how many it has.
    Paused(usize, usize),
    Whole,
    /// It cannot be, unless the reader asks for it again.
    Failed,
}

/// What there is to read without the server, and what is still to come.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Copied {
    pub series: Vec<Series>,
    pub started: Vec<Book>,
    pub states: HashMap<Key, Copy>,
    /// All those that are to be, in the order of their series.
    pub books: Vec<Downloaded>,
    /// Those that are not whole yet, in the order in which they are copied.
    pub queue: Vec<Key>,
    /// What the device has left, in bytes.
    pub free: u64,
    /// The device has no room for the rest.
    pub lacks_room: bool,
}

/// A book that was asked for, whole or not.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Downloaded {
    pub book: Book,
    /// In bytes, once it is whole.
    pub size: Option<u64>,
}

/// The copies that belong to one reader of one server.
pub struct Copies {
    shelf: ShelfId,
    directory: PathBuf,
    kept: Mutex<Kept>,
    /// Held by whoever writes, before what is kept: who only reads, as a page that is
    /// turned, does not wait for the drive.
    writing: Mutex<()>,
    /// Taken by the pages that are read from the server: the copies wait for them.
    pub(crate) way: Way,
}

/// What is free where the copies are, and in the cache, which the files that hold
/// a whole book come through: it may be on another device.
type Rooms = [Option<u64>; 2];

struct Kept {
    /// By the ids of the series.
    series: Notes<KeptSeries>,
    /// How many pages of the book that is being copied are there.
    under_way: Option<(String, usize)>,
    /// Those that come after the others: the server did not give them.
    later: HashSet<String>,
    /// How much was free on the device when there was no room for the rest.
    room_left: Option<Rooms>,
    /// Nothing is copied over the network that there is.
    is_held: bool,
    is_closed: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct KeptSeries {
    title: String,
    authors: Vec<String>,
    edition: Option<String>,
    year: Option<i16>,
    genres: Vec<String>,
    summary: String,
    flow: Option<Flow>,
    kind: Option<Kind>,
    /// In the order in which they are read.
    books: Vec<KeptBook>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct KeptBook {
    id: String,
    name: Name,
    is_novel: bool,
    pages: usize,
    progress: Progress,
    /// That of the last place that the server gave.
    mark: Option<Mark>,
    stage: Stage,
    /// Until it is whole, those that have a smaller one come before it.
    turn: usize,
    /// How many of its pages were there when the reader had it wait.
    paused: Option<usize>,
    /// In bytes, once it is whole.
    size: Option<u64>,
}

/// A book to copy.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Next {
    /// The id of its series.
    pub series: String,
    pub book: String,
    pub is_novel: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
enum Stage {
    Awaited,
    /// All its pages are there, and what tells about them.
    Whole,
    Failed,
}

/// Where the copies of all the readers are, each in a directory of their own.
#[derive(Debug, Clone)]
pub struct Store(PathBuf);

impl Store {
    pub fn new(directory: PathBuf) -> Self {
        Self(directory)
    }

    /// Where the copies of the reader who has this name are, which holds the address
    /// of their server.
    fn own(&self, name: &str) -> PathBuf {
        let own = Uuid::new_v5(&Uuid::NAMESPACE_URL, name.as_bytes());
        self.0.join(own.to_string())
    }

    pub fn open(&self, name: &str, shelf: ShelfId) -> io::Result<Copies> {
        let directory = self.own(name);
        let copies = Copies {
            shelf,
            writing: Mutex::default(),
            way: Way::default(),
            kept: Mutex::new(Kept {
                series: Notes::open(directory.join(NOTES))?,
                under_way: None,
                later: HashSet::new(),
                room_left: None,
                is_held: false,
                is_closed: false,
            }),
            directory,
        };
        if let Err(error) = self.tidy(&copies) {
            warn!(%error, "books that nobody can read are left on this device");
        }
        copies.measure();
        Ok(copies)
    }

    /// Removes the books that no note tells of.
    fn tidy(&self, copies: &Copies) -> io::Result<()> {
        let known: HashSet<PathBuf> = {
            let kept = copies.kept();
            let all = kept.series.iter();
            let ids = all.flat_map(|(id, series)| {
                let books = series.books.iter().map(|book| &*book.id);
                books.chain([id])
            });
            ids.map(|id| copies.place(id)).collect()
        };
        let entries = match fs::read_dir(&copies.directory) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
            entries => entries?,
        };
        let mut others = Vec::new();
        for entry in entries {
            let entry = entry?;
            let name = entry.file_name();
            let is_place = name
                .to_str()
                .is_some_and(|name| Uuid::parse_str(name).is_ok());
            if is_place && !known.contains(&entry.path()) {
                others.push(entry.path());
            }
        }
        self.discard(others)
    }

    /// Removes the copies of a reader.
    pub fn remove(&self, name: &str) -> io::Result<()> {
        self.discard(vec![self.own(name)])
    }

    /// Removes the copies of all the readers but these.
    pub fn remove_others(&self, names: &[&str]) -> io::Result<()> {
        let kept: Vec<PathBuf> = names.iter().map(|name| self.own(name)).collect();
        let entries = match fs::read_dir(&self.0) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
            entries => entries?,
        };
        let mut others = Vec::new();
        for entry in entries {
            let entry = entry?;
            if kept.contains(&entry.path()) {
                continue;
            }
            // Something else than this may have left a file.
            if entry.file_type()?.is_dir() {
                others.push(entry.path());
            } else {
                fs::remove_file(entry.path())?;
            }
        }
        self.discard(others)
    }

    /// Has these directories leave their places at once, and the disk on a thread of
    /// its own: they may hold much. What is left of them goes at the next start.
    fn discard(&self, directories: Vec<PathBuf>) -> io::Result<()> {
        let mut removed = Vec::new();
        for directory in directories {
            let away = self.0.join(Uuid::new_v4().to_string());
            match fs::rename(directory, &away) {
                Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                moved => {
                    moved?;
                    removed.push(away);
                }
            }
        }
        if removed.is_empty() {
            return Ok(());
        }
        let removing = thread::Builder::new().name("removing".to_owned());
        removing.spawn(move || {
            for directory in removed {
                if let Err(error) = remove(&directory) {
                    warn!(%error, "copies that nobody can read are left on this device");
                }
            }
        })?;
        Ok(())
    }
}

fn remove(directory: &Path) -> io::Result<()> {
    match fs::remove_dir_all(directory) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        removed => removed,
    }
}

/// The turn of whoever writes.
struct Writing<'a> {
    copies: &'a Copies,
    _turn: MutexGuard<'a, ()>,
}

impl Writing<'_> {
    /// Writes the change, then has the others see it.
    fn change(&self, change: impl FnOnce(&mut Notes<KeptSeries>) -> io::Result<()>) -> Result<()> {
        let mut series = self.copies.kept().series.clone();
        let changed = change(&mut series);
        self.copies.kept().series = series;
        Ok(changed?)
    }

    fn change_books(&self, change: impl Fn(&mut KeptBook)) -> Result<()> {
        self.change(|series| {
            let mut all = series.all();
            for series in all.values_mut() {
                series.books.iter_mut().for_each(&change);
            }
            series.keep_all(all)
        })
    }
}

impl Copies {
    pub fn shelf(&self) -> ShelfId {
        self.shelf
    }

    fn kept(&self) -> MutexGuard<'_, Kept> {
        self.kept.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn key(&self, id: &str) -> Key {
        Key {
            shelf: self.shelf,
            id: id.to_owned(),
        }
    }

    /// Where the pages go that are only kept while their book is read.
    pub(crate) fn directory_of_pages(&self) -> PathBuf {
        self.directory.join("read")
    }

    pub(crate) fn place_of_page(&self, book: &str, index: usize) -> PathBuf {
        let name = Uuid::new_v5(&Uuid::NAMESPACE_URL, book.as_bytes());
        self.directory_of_pages().join(format!("{name}-{index}"))
    }

    /// A page that is here because its book is being read.
    pub fn page_that_is_read(&self, book: &str, index: usize) -> Option<Vec<u8>> {
        fs::read(self.place_of_page(book, index)).ok()
    }

    fn series(&self, id: &str) -> Option<KeptSeries> {
        self.kept().series.of(id)
    }

    /// The directory of a book or a series, whatever its id holds.
    fn place(&self, id: &str) -> PathBuf {
        let name = Uuid::new_v5(&Uuid::NAMESPACE_URL, id.as_bytes());
        self.directory.join(name.to_string())
    }

    fn write(&self) -> Writing<'_> {
        let turn = self.writing.lock();
        Writing {
            copies: self,
            _turn: turn.unwrap_or_else(PoisonError::into_inner),
        }
    }

    /// To change what is kept, unless the copies are closed.
    fn change(&self) -> Result<Writing<'_>> {
        let writing = self.write();
        if self.kept().is_closed {
            return Err(Error::Unwanted);
        }
        Ok(writing)
    }

    /// Nothing is written any more, by whoever still holds the copies.
    pub fn close(&self) {
        let _writing = self.write();
        self.kept().is_closed = true;
    }

    /// Finds the size of the books that came before it was remembered.
    fn measure(&self) {
        let measured = self.change().and_then(|writing| {
            writing.change_books(|book| {
                if book.stage == Stage::Whole && book.size.is_none() {
                    book.size = files::size(&self.place(&book.id)).ok();
                }
            })
        });
        if let Err(error) = measured {
            warn!(%error, "the size of some copies is not known");
        }
    }

    // What the reader wants.

    /// Has these books of a series copied, beside those that are already.
    pub fn want(&self, details: &Details, books: &[Key]) -> Result<()> {
        let id = &details.series.key.id;
        let writing = self.change()?;
        let kept = self.kept();
        let before = kept.series.of(id).map_or(Vec::new(), |series| series.books);
        let last = Self::queue(&kept).last().map(|(_, book)| book.turn);
        drop(kept);
        let turn = last.map_or(0, |last| last + 1);
        let mut wanted = Vec::new();
        for book in &details.books {
            let known = before.iter().find(|known| known.id == book.key.id);
            let is_asked = books.contains(&book.key);
            let stage = match known.map(|known| known.stage) {
                None if !is_asked => continue,
                None => Stage::Awaited,
                Some(Stage::Failed) if is_asked => Stage::Awaited,
                Some(stage) => stage,
            };
            // The server may not know how many there are.
            let whole = known.filter(|_| stage == Stage::Whole);
            let awaited = known.filter(|known| known.stage == Stage::Awaited);
            wanted.push(KeptBook {
                id: book.key.id.clone(),
                name: book.name.clone(),
                is_novel: book.is_novel,
                pages: match (known, book.pages) {
                    (Some(known), 0) => known.pages,
                    (_, pages) => whole.map_or(pages, |known| known.pages),
                },
                progress: book.progress,
                mark: book.mark,
                stage,
                turn: awaited.map_or(turn, |known| known.turn),
                paused: awaited.and_then(|known| known.paused),
                size: whole.and_then(|known| known.size),
            });
        }
        // Those that the server does not have any more are still there to read.
        let is_gone = |book: &KeptBook| wanted.iter().all(|it| it.id != book.id);
        let gone: Vec<KeptBook> = before.into_iter().filter(is_gone).collect();
        wanted.extend(gone);
        self.kept().room_left = None;
        let series = KeptSeries {
            title: details.series.title.clone(),
            authors: details.authors.clone(),
            edition: details.series.edition.clone(),
            year: details.series.year,
            genres: details.genres.clone(),
            summary: details.summary.clone(),
            flow: details.flow,
            kind: details.series.kind,
            books: wanted,
        };
        writing.change(|all| all.keep(id, series))
    }

    /// Removes these books of a series from the device.
    pub fn drop_books(&self, series: &str, books: &[Key]) -> Result<()> {
        let writing = self.change()?;
        self.kept().room_left = None;
        let Some(mut note) = self.series(series) else {
            return Ok(());
        };
        note.books
            .retain(|book| books.iter().all(|it| it.id != book.id));
        if note.books.is_empty() {
            writing.change(|all| all.forget(series))?;
            remove(&self.place(series))?;
        } else {
            writing.change(|all| all.keep(series, note))?;
        }
        for book in books {
            remove(&self.place(&book.id))?;
        }
        Ok(())
    }

    /// Removes a series from the device, with the books that are not there yet.
    pub fn drop_series(&self, series: &str) -> Result<()> {
        let books = self.series(series).map(|it| it.books);
        let books = books.into_iter().flatten().map(|book| self.key(&book.id));
        self.drop_books(series, &books.collect::<Vec<_>>())
    }

    /// Gives up all the books that are not whole, but for those that are paused.
    pub fn give_up(&self) -> Result<()> {
        let all = self.kept().series.all();
        for (id, series) in all {
            let books = series.books.iter();
            let awaited =
                books.filter(|book| book.stage == Stage::Awaited && book.paused.is_none());
            let awaited: Vec<Key> = awaited.map(|book| self.key(&book.id)).collect();
            if !awaited.is_empty() {
                self.drop_books(&id, &awaited)?;
            }
        }
        Ok(())
    }

    /// Copies the books in this order, and those that are not in it after them.
    pub fn arrange(&self, order: &[Key]) -> Result<()> {
        let writing = self.change()?;
        let mut kept = self.kept();
        let turn_of = |id: &str| order.iter().position(|it| it.id == id);
        let queue = Self::queue(&kept);
        let mut ids: Vec<String> = queue.iter().map(|(_, book)| book.id.clone()).collect();
        ids.sort_by_key(|id| turn_of(id).unwrap_or(order.len()));
        // The server is asked again even for those that it did not give.
        kept.later.clear();
        kept.room_left = None;
        drop(kept);
        writing.change_books(|book| {
            if let Some(turn) = ids.iter().position(|id| *id == book.id) {
                book.turn = turn;
            }
        })
    }

    /// Has these books wait until the reader says otherwise, or go on.
    pub fn pause(&self, books: &[Key], is_paused: bool) -> Result<()> {
        let writing = self.change()?;
        self.kept().room_left = None;
        writing.change_books(|book| {
            if books.iter().any(|it| it.id == book.id) {
                let before = book.paused.unwrap_or_else(|| self.count_pages(&book.id));
                book.paused = is_paused.then_some(before);
            }
        })
    }

    /// How many of the pages of a book are there.
    fn count_pages(&self, book: &str) -> usize {
        let files = fs::read_dir(self.place(book))
            .into_iter()
            .flatten()
            .flatten();
        let names = files.filter_map(|file| file.file_name().into_string().ok());
        names.filter(|name| name.parse::<usize>().is_ok()).count()
    }

    /// Whether the books wait for another network.
    pub fn hold(&self, is_held: bool) {
        self.kept().is_held = is_held;
    }

    // What the copier does.

    /// The book to copy now; none while they wait for another network, and once the
    /// copies are closed.
    pub fn next(&self) -> Option<Next> {
        let kept = self.kept();
        let (series, book) = Self::due(&kept)?;
        Some(Next {
            series: series.to_owned(),
            book: book.id.clone(),
            is_novel: book.is_novel,
        })
    }

    /// The books that are not whole yet, with the ids of their series, in the order
    /// in which they are copied.
    fn queue(kept: &Kept) -> Vec<(&str, &KeptBook)> {
        let all = kept.series.iter();
        let books = all.flat_map(|(id, series)| series.books.iter().map(move |book| (id, book)));
        let mut queue: Vec<_> = books
            .filter(|(_, book)| book.stage == Stage::Awaited)
            .collect();
        queue.sort_by_key(|(_, book)| book.turn);
        queue
    }

    /// The one of them that is copied now.
    fn due(kept: &Kept) -> Option<(&str, &KeptBook)> {
        if kept.is_closed || kept.is_held {
            return None;
        }
        let queue = Self::queue(kept).into_iter();
        let going = queue.filter(|(_, book)| book.paused.is_none());
        let under_way = kept.under_way.as_ref().map(|(book, _)| book);
        // One that is tried again keeps its turn while it is copied.
        going.min_by_key(|(_, book)| kept.later.contains(&book.id) && under_way != Some(&book.id))
    }

    fn is_due(kept: &Kept, book: &str) -> bool {
        Self::due(kept).is_some_and(|(_, due)| due.id == book)
    }

    /// The next to be whole, with the title of its series. `None` when there is nothing
    /// left to copy, or no room for it.
    pub fn underway(&self) -> Option<Underway> {
        let kept = self.kept();
        if kept.is_closed || kept.room_left.is_some() {
            return None;
        }
        let mut awaited = Self::queue(&kept);
        awaited.retain(|(_, book)| book.paused.is_none());
        let current = kept.under_way.as_ref().and_then(|(id, there)| {
            let (series, book) = awaited.iter().find(|(_, book)| book.id == *id)?;
            let part = *there as f64 / book.pages.max(1) as f64;
            Some((*series, Going::Copying(part)))
        });
        let next = awaited.first();
        let (series, progress) =
            current.or_else(|| next.map(|(series, _)| (*series, Going::Waiting)))?;
        Some(Underway {
            name: Some(kept.series.of(series)?.title),
            progress: if kept.is_held {
                Going::WaitingForWifi
            } else {
                progress
            },
            left: awaited.len(),
        })
    }

    /// The book that is being copied.
    pub fn under_way(&self) -> Option<String> {
        self.kept().under_way.as_ref().map(|(book, _)| book.clone())
    }

    /// The other books come before this one.
    pub fn put_off(&self, book: &str) {
        let mut kept = self.kept();
        kept.under_way = None;
        // Once they have all been, they start again in their order.
        if !kept.later.insert(book.to_owned()) {
            kept.later.clear();
            kept.later.insert(book.to_owned());
        }
    }

    fn rooms(&self) -> Rooms {
        let cache = files::cache().and_then(|cache| files::room(&cache).ok());
        [files::room(&self.directory).ok(), cache]
    }

    pub fn stop_for_room(&self) {
        let mut kept = self.kept();
        kept.under_way = None;
        kept.room_left = Some(self.rooms());
    }

    pub fn lacks_room(&self) -> bool {
        self.kept().room_left.is_some()
    }

    /// Whether the device has as little room as when the copies stopped for it.
    pub fn is_full(&self) -> bool {
        let is_gained = |before: Rooms| {
            let mut rooms = before.into_iter().zip(self.rooms());
            rooms.any(|(before, now)| now > before.map(|before| before + GAIN))
        };
        self.kept()
            .room_left
            .is_some_and(|before| !is_gained(before))
    }

    /// Whether it is to be copied, now or in its turn.
    pub fn awaits(&self, book: &str) -> bool {
        let kept = self.kept();
        let mut queue = Self::queue(&kept).into_iter();
        !kept.is_closed && queue.any(|(_, it)| it.id == book && it.paused.is_none())
    }

    /// Whether it is the one to copy, over the network that there is.
    pub fn may_copy(&self, book: &str) -> bool {
        Self::is_due(&self.kept(), book)
    }

    fn wants(&self, book: &str) -> bool {
        let kept = self.kept();
        let mut all = kept.series.values().flat_map(|series| &series.books);
        !kept.is_closed && all.any(|it| it.id == book)
    }

    pub fn has_page(&self, book: &str, index: usize) -> bool {
        self.place(book).join(index.to_string()).is_file()
    }

    pub fn has_cover(&self, of: &Cover) -> bool {
        self.cover_place(of).is_file()
    }

    /// Says how many of the pages are there; false when the book is not to be copied
    /// any more, or not now.
    pub fn reach(&self, book: &str, pages: usize) -> bool {
        let mut kept = self.kept();
        let goes_on = Self::is_due(&kept, book);
        kept.under_way = goes_on.then(|| (book.to_owned(), pages));
        kept.room_left = None;
        goes_on
    }

    /// Starts to copy a book, or goes on when it is still the same one: pages of
    /// two files do not go together. The server may not have told how many there are.
    pub fn begin(&self, book: &str, pages: &Pages) -> Result<()> {
        let writing = self.write();
        if self.wants(book) {
            let place = self.place(book);
            let before = bathynomos_kit::files::read(&place.join(PAGES))
                .ok()
                .flatten();
            if before.as_ref() != Some(pages) {
                remove(&place)?;
                bathynomos_kit::files::keep(&place.join(PAGES), pages)?;
            }
            writing.change_books(|it| {
                if it.id == book {
                    it.pages = pages.sizes.len();
                }
            })?;
        }
        Ok(())
    }

    /// Keeps a page, unless the book is not wanted any more.
    pub fn put_page(&self, book: &str, index: usize, picture: &[u8]) -> Result<()> {
        // Held so that a book that is removed does not come back.
        let _writing = self.write();
        if self.wants(book) {
            files::make_sure_of_room(&self.directory, picture.len() as u64)?;
            bathynomos_kit::files::replace(&self.place(book).join(index.to_string()), picture)?;
        }
        Ok(())
    }

    /// Keeps the file of a novel, unless it is not wanted any more.
    pub fn put_novel(&self, book: &str, novel: &mut dyn Source) -> Result<()> {
        if !self.wants(book) {
            return Ok(());
        }
        let place = self.place(book);
        // With what was left of a copy that did not end.
        remove(&place)?;
        files::make_sure_of_room(&self.directory, novel.seek(SeekFrom::End(0))?)?;
        novel.rewind()?;
        let copied = bathynomos_kit::files::copy(&place, novel)?;
        // Held so that a book that is removed does not come back.
        let _writing = self.write();
        if self.wants(book) {
            copied.persist(place.join(NOVEL)).map_err(io::Error::from)?;
        } else if !self.kept().is_closed {
            // Once closed, the place is that of another who has the same name.
            remove(&place)?;
        }
        Ok(())
    }

    pub fn put_cover(&self, of: &Cover, picture: &[u8]) -> Result<()> {
        let _writing = self.write();
        let is_wanted = match of {
            Cover::Series(id) => !self.kept().is_closed && self.series(id).is_some(),
            Cover::Book(id) => self.wants(id),
        };
        if is_wanted {
            bathynomos_kit::files::replace(&self.cover_place(of), picture)?;
        }
        Ok(())
    }

    /// All the pages are there.
    pub fn finish(&self, series: &str, book: &str, pages: usize) -> Result<()> {
        let size = files::size(&self.place(book))?;
        self.end(series, book, |it| {
            it.pages = pages;
            it.size = Some(size);
            it.stage = Stage::Whole;
            Ok(())
        })
    }

    pub fn fail(&self, series: &str, book: &str) -> Result<()> {
        self.end(series, book, |it| {
            it.stage = Stage::Failed;
            Ok(())
        })
    }

    /// The copy of a book has ended, one way or the other. Nothing is written of
    /// one that is not wanted any more.
    fn end(
        &self,
        series: &str,
        book: &str,
        change: impl FnOnce(&mut KeptBook) -> Result<()>,
    ) -> Result<()> {
        let writing = self.change()?;
        let mut kept = self.kept();
        kept.under_way = None;
        kept.later.remove(book);
        drop(kept);
        let Some(mut note) = self.series(series) else {
            return Ok(());
        };
        if let Some(book) = note.books.iter_mut().find(|it| it.id == book) {
            change(book)?;
        }
        writing.change(|all| all.keep(series, note))
    }

    /// How far each book is copied, of those that are to be.
    pub fn states(&self) -> HashMap<Key, Copy> {
        let kept = self.kept();
        let books = kept.series.values().flat_map(|series| &series.books);
        let state = |book: &KeptBook| match (&kept.under_way, book.paused) {
            _ if book.stage == Stage::Whole => Copy::Whole,
            _ if book.stage == Stage::Failed => Copy::Failed,
            (_, Some(there)) => Copy::Paused(there, book.pages),
            _ if kept.is_held => Copy::WaitingForWifi,
            (Some((id, there)), None) if *id == book.id => Copy::Part(*there, book.pages),
            _ => Copy::Waiting,
        };
        books
            .map(|book| (self.key(&book.id), state(book)))
            .collect()
    }

    // What there is to read without the server.

    fn book(&self, id: &str, series: &KeptSeries, book: &KeptBook) -> Book {
        Book {
            key: self.key(&book.id),
            series: self.key(id),
            series_title: series.title.clone(),
            name: book.name.clone(),
            is_novel: book.is_novel,
            pages: book.pages,
            progress: book.progress,
            mark: book.mark,
            left_here: None,
            series_read: None,
        }
    }

    /// All the books that were asked for, those of a series in their order.
    fn downloaded(&self) -> Vec<Downloaded> {
        let all = self.kept().series.all();
        let books = all.iter().flat_map(|(id, series)| {
            series.books.iter().map(move |book| Downloaded {
                book: self.book(id, series, book),
                size: book.size,
            })
        });
        books.collect()
    }

    fn queued(&self) -> Vec<Key> {
        let kept = self.kept();
        let queue = Self::queue(&kept).into_iter();
        queue.map(|(_, book)| self.key(&book.id)).collect()
    }

    fn describe(&self, id: &str, series: &KeptSeries) -> Details {
        let key = self.key(id);
        let books = series.books.iter();
        let whole = books.filter(|book| book.stage == Stage::Whole);
        let books: Vec<Book> = whole.map(|book| self.book(id, series, book)).collect();
        let unread = books.iter().filter(|book| !book.progress.finished).count();
        Details {
            series: Series {
                key,
                title: series.title.clone(),
                authors: series.authors.clone(),
                edition: series.edition.clone(),
                year: series.year,
                unread: Some(unread),
                books: Some(books.len()),
                kind: series.kind.or_else(|| {
                    let is_novel = books.iter().all(|book| book.is_novel);
                    Some(Kind::told(is_novel, series.flow))
                }),
                added: None,
                read: books.iter().filter_map(|book| book.progress.at).max(),
            },
            authors: series.authors.clone(),
            genres: series.genres.clone(),
            summary: series.summary.clone(),
            flow: series.flow,
            books,
        }
    }

    pub fn copied(&self) -> Copied {
        let all = self.all();
        Copied {
            series: all.iter().map(|details| details.series.clone()).collect(),
            started: shelf::started(all),
            states: self.states(),
            books: self.downloaded(),
            queue: self.queued(),
            free: files::room(&self.directory).unwrap_or_default(),
            lacks_room: self.lacks_room(),
        }
    }

    /// The series that have a book that can be read, in alphabetical order.
    pub fn all(&self) -> Vec<Details> {
        let kept = self.kept();
        let all = kept.series.all();
        let mut all: Vec<Details> = all
            .iter()
            .map(|(id, series)| self.describe(id, series))
            .filter(|details| !details.books.is_empty())
            .collect();
        all.sort_by(|a, b| naming::title_order(&a.series.title, &b.series.title));
        all
    }

    pub fn search(&self, words: &str) -> Vec<Series> {
        shelf::with_words(self.all().into_iter().map(|it| it.series), words)
    }

    pub fn details(&self, series: &str) -> Option<Details> {
        let details = self.describe(series, &self.series(series)?);
        (!details.books.is_empty()).then_some(details)
    }

    /// Adds what is known here: the books that the server does not list any more,
    /// and how many pages the others have, which it may not know.
    pub fn complete(&self, mut details: Details) -> Details {
        let here = self.details(&details.series.key.id);
        let books = here.into_iter().flat_map(|here| here.books);
        for book in books {
            match details.books.iter_mut().find(|it| it.key == book.key) {
                Some(listed) => listed.pages = book.pages,
                None => details.books.push(book),
            }
        }
        details
    }

    /// Has a book copied from its beginning.
    fn ask_again(&self, book: &str) -> Result<()> {
        self.change()?.change_books(|it| {
            if it.id == book {
                it.stage = Stage::Awaited;
                it.size = None;
            }
        })
    }

    pub fn pages(&self, book: &str) -> Option<Pages> {
        let place = self.whole(book)?;
        let pages = bathynomos_kit::files::read(&place.join(PAGES));
        if pages.as_ref().is_err_and(bathynomos_kit::files::is_damage)
            && let Err(error) = self.ask_again(book)
        {
            warn!(%error, "a book that cannot be read stays among the copies");
        }
        pages.ok()?
    }

    pub fn novel(&self, book: &str) -> Option<Box<dyn Source>> {
        let file = fs::File::open(self.whole(book)?.join(NOVEL)).ok()?;
        Some(Box::new(file))
    }

    /// The file of the picture of a page. Those of a book that is not whole may
    /// not go with what the server has now.
    pub fn page(&self, book: &str, index: usize) -> Option<Vec<u8>> {
        fs::read(self.whole(book)?.join(index.to_string())).ok()
    }

    pub fn is_whole(&self, book: &str) -> bool {
        self.whole(book).is_some()
    }

    /// Where a book is, once all its pages are there.
    fn whole(&self, book: &str) -> Option<PathBuf> {
        let kept = self.kept();
        let mut all = kept.series.values().flat_map(|series| &series.books);
        all.find(|it| it.id == book && it.stage == Stage::Whole)?;
        Some(self.place(book))
    }

    pub fn cover(&self, of: &Cover) -> Option<Vec<u8>> {
        fs::read(self.cover_place(of)).ok()
    }

    fn cover_place(&self, of: &Cover) -> PathBuf {
        let (Cover::Series(id) | Cover::Book(id)) = of;
        self.place(id).join(COVER)
    }

    /// Remembers where the reader is, for when the server cannot tell it.
    pub fn mark(&self, book: &str, progress: Progress) -> Result<()> {
        self.change()?.change_books(|it| {
            if it.id == book {
                it.progress = progress;
            }
        })
    }

    /// Remembers what the server tells of a series.
    pub fn refresh(&self, books: &[Book]) -> Result<()> {
        self.change()?.change_books(|it| {
            if let Some(book) = books.iter().find(|book| book.key.id == it.id) {
                it.progress = book.progress;
                it.mark = book.mark;
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;
    use std::time::Duration;

    use super::*;

    #[test]
    fn a_book_that_no_note_tells_of_does_not_stay()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let directory = tempfile::tempdir()?;
        let store = Store::new(directory.path().to_owned());
        let own = store.own("reader");
        let book = own.join(Uuid::new_v5(&Uuid::NAMESPACE_URL, b"book").to_string());
        let read = own.join("read");
        fs::create_dir_all(&book)?;
        fs::create_dir(&read)?;
        // To read a directory fails, whoever runs this.
        fs::create_dir(own.join(NOTES))?;
        assert!(store.open("reader", 1).is_err());
        assert!(book.exists());
        fs::remove_dir(own.join(NOTES))?;
        fs::write(own.join(NOTES), "{\"series\":{}}")?;
        store.open("reader", 1)?;
        assert!(!book.exists() && read.exists());
        Ok(())
    }

    #[test]
    fn a_copy_that_cannot_be_read_is_asked_for_again()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let directory = tempfile::tempdir()?;
        let copies = Store::new(directory.path().to_owned()).open("reader", 1)?;
        let book = KeptBook {
            id: "book".to_owned(),
            name: Name::default(),
            is_novel: false,
            pages: 1,
            progress: Progress::default(),
            mark: None,
            stage: Stage::Whole,
            turn: 0,
            paused: None,
            size: Some(1),
        };
        let series = KeptSeries {
            title: String::new(),
            authors: Vec::new(),
            edition: None,
            year: None,
            genres: Vec::new(),
            summary: String::new(),
            flow: None,
            kind: None,
            books: vec![book],
        };
        copies.change()?.change(|all| all.keep("series", series))?;
        let pages = copies.place("book").join(PAGES);
        // To read a directory fails, whoever runs this.
        fs::create_dir_all(&pages)?;
        assert!(copies.pages("book").is_none() && copies.is_whole("book"));
        fs::remove_dir(&pages)?;
        fs::write(&pages, "{")?;
        assert!(copies.pages("book").is_none() && copies.awaits("book"));
        Ok(())
    }

    #[test]
    fn a_page_does_not_wait_for_what_is_written()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let directory = tempfile::tempdir()?;
        let copies = Store::new(directory.path().to_owned()).open("reader", 1)?;
        thread::scope(|scope| {
            copies.write().change(|_| {
                let (tells, told) = mpsc::channel();
                scope.spawn(|| {
                    let _ = tells.send(copies.is_whole("book"));
                    drop(tells);
                });
                let is_whole = told.recv_timeout(Duration::from_secs(10));
                assert_eq!(is_whole, Ok(false));
                Ok(())
            })
        })?;
        Ok(())
    }
}
