//! Reads the covers and the pages that the view shows, on threads of its own,
//! and the pages that come next before they are asked for.

use std::collections::HashMap;
use std::collections::hash_map::Entry;
use std::io;
use std::num::NonZero;
use std::ops::Range;
use std::str::FromStr;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use bathynomos_kit::memo::Memo;
use bathynomos_kit::readers::{Count, Read, Readers};
use image::DynamicImage;
use tracing::{info, warn};

use crate::novel::{Novels, Sight};
use crate::picture::{self, Coded, Picture, Tones};
use crate::room::{Place, Room};
use crate::shelf::{self, Cover, Key, ShelfId, Size};
use crate::shelves::Shelves;

/// For each shelf: one that does not answer keeps none of the others waiting. Most of
/// the time goes in waiting for the server. Two are left to the pages. The next pages
/// come one by one, for the first of them to be there sooner on a slow network.
const READERS: Count = Count {
    threads: 6,
    others: 4,
    ahead: 1,
};

/// A page that takes longer to come leaves a line in the journal, with what took it.
const SLOW: Duration = Duration::from_secs(1);

/// How much memory the pictures may take, in bytes.
#[derive(Debug, Clone, Copy)]
pub struct Limits {
    /// The last covers, as their files hold them, which the home screen shows at
    /// several sizes.
    pub covers: usize,
    /// The pages that are seen, as their files hold them, to enlarge them at once.
    pub pages: usize,
    /// The pictures at their size on the screen.
    pub fitted: usize,
    /// What is decoded at once.
    pub decoded: u64,
    /// The largest picture that is decoded: a larger one cannot be read.
    pub largest: u64,
    /// What the screen shows.
    pub tones: Tones,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            covers: 16 << 20,
            pages: 64 << 20,
            fitted: 64 << 20,
            decoded: 128 << 20,
            // More than any page takes, at eight bytes for each pixel.
            largest: 1 << 30,
            tones: Tones::Colours,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Subject {
    Cover(ShelfId, Cover),
    Page(Key, usize),
    /// A page shown small among its neighbours, to find a place in the book.
    SmallPage(Key, usize),
    /// A page of a novel, which is drawn at one size.
    Text(Key, Sight),
}

impl Subject {
    fn shelf(&self) -> ShelfId {
        match self {
            Self::Cover(shelf, _) => *shelf,
            Self::Page(book, _) | Self::SmallPage(book, _) | Self::Text(book, _) => book.shelf,
        }
    }
}

/// A picture at a width in pixels, or some rows of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Asked {
    pub subject: Subject,
    pub width: u32,
    /// The first row and how many there are; all of them without.
    pub rows: Option<(u32, u32)>,
    /// That of the text: red, green and blue.
    pub ink: [u8; 3],
}

/// The name that the view knows the pictures by.
pub const PROVIDER: &str = "reader";

/// The address of a picture in the view, without its width.
pub fn address(subject: &Subject) -> String {
    let path = match subject {
        Subject::Cover(shelf, Cover::Series(id)) => format!("series/{shelf}/{id}/0/"),
        Subject::Cover(shelf, Cover::Book(id)) => format!("book/{shelf}/{id}/0/"),
        Subject::Page(key, page) => format!("page/{}/{}/{page}/", key.shelf, key.id),
        Subject::SmallPage(key, page) => format!("small/{}/{}/{page}/", key.shelf, key.id),
        Subject::Text(key, Sight { layout, part, page }) => {
            format!("text/{}/{}/{layout}-{part}-{page}/", key.shelf, key.id)
        }
    };
    format!("image://{PROVIDER}/{path}")
}

/// Something else than [`address`] made it.
#[derive(Debug, thiserror::Error)]
#[error("this is not the address of a picture")]
pub struct NotAddress;

impl FromStr for Asked {
    type Err = NotAddress;

    /// Reads what follows the provider in an [`address`], with the width after it,
    /// and then the rows if any, or the ink of a text.
    fn from_str(address: &str) -> Result<Self, NotAddress> {
        let parts: Vec<&str> = address.split('/').collect();
        let number = |text: &str| text.parse::<u32>().map_err(|_| NotAddress);
        let (&[kind, shelf, id, page, width], rows) =
            parts.split_first_chunk().ok_or(NotAddress)?;
        let shelf = shelf.parse().map_err(|_| NotAddress)?;
        let id = id.to_owned();
        let mut ink = [0; 3];
        if kind == "text"
            && let [colour] = rows
        {
            let colour = u32::from_str_radix(colour, 16).map_err(|_| NotAddress)?;
            let [_, red, green, blue] = colour.to_be_bytes();
            ink = [red, green, blue];
        }
        Ok(Self {
            ink,
            subject: match kind {
                "series" => Subject::Cover(shelf, Cover::Series(id)),
                "book" => Subject::Cover(shelf, Cover::Book(id)),
                "page" => Subject::Page(Key { shelf, id }, page.parse().map_err(|_| NotAddress)?),
                "small" => {
                    Subject::SmallPage(Key { shelf, id }, page.parse().map_err(|_| NotAddress)?)
                }
                "text" => {
                    let mut parts = page.split('-');
                    let mut next = || parts.next().ok_or(NotAddress);
                    let sight = Sight {
                        layout: next()?.parse().map_err(|_| NotAddress)?,
                        part: next()?.parse().map_err(|_| NotAddress)?,
                        page: next()?.parse().map_err(|_| NotAddress)?,
                    };
                    Subject::Text(Key { shelf, id }, sight)
                }
                _ => return Err(NotAddress),
            },
            width: number(width)?,
            rows: match rows {
                [] | [_] if kind == "text" => None,
                [] => None,
                [top, height] => Some((number(top)?, number(height)?)),
                _ => return Err(NotAddress),
            },
        })
    }
}

/// Who waits for a picture.
pub trait Reply: Send {
    /// Whether it still does.
    fn is_wanted(&self) -> bool;
    /// Takes the pixels, as [`Picture::rows`] gives them; none when the picture
    /// is missing.
    fn finish(self: Box<Self>, width: u32, height: u32, pixels: &[u8]);
    /// The picture is missing. It may be there later when this is passing: its
    /// server did not answer.
    fn miss(self: Box<Self>, _is_passing: bool) {
        self.finish(0, 0, &[]);
    }
}

#[derive(Debug, thiserror::Error)]
enum Error {
    #[error(transparent)]
    Shelf(#[from] shelf::Error),
    #[error(transparent)]
    Picture(#[from] picture::Error),
}

impl Error {
    fn is_unwanted(&self) -> bool {
        matches!(
            self,
            Self::Shelf(shelf::Error::Unwanted) | Self::Picture(picture::Error::Unwanted)
        )
    }
}

type Learn = Box<dyn Fn(Key, usize, Size) + Send + Sync>;

/// The threads end with it.
pub struct Gallery {
    inner: Arc<Inner>,
    /// Those of a server that is gone have nothing more to do.
    readers: Mutex<HashMap<ShelfId, Readers<Reading>>>,
}

/// What the threads of a shelf read.
struct Reading(Arc<Inner>);

struct Inner {
    shelves: Arc<Shelves>,
    novels: Arc<Novels>,
    covers: Memo<(ShelfId, Cover), Vec<u8>>,
    pages: Memo<(Key, usize), DynamicImage>,
    fitted: Memo<(Subject, u32), Picture>,
    /// The pages to prepare. One that is on its way and no more of them is given up.
    ahead: Mutex<Vec<(Key, usize)>>,
    /// Held to read a small page. One at a time, they leave the drive and the
    /// processor to the pages that are read.
    small: Mutex<()>,
    room: Room,
    tones: Tones,
    /// Told the size of each page that is read.
    learn: Learn,
}

impl Gallery {
    pub fn open(
        shelves: Arc<Shelves>,
        novels: Arc<Novels>,
        limits: Limits,
        learn: Learn,
    ) -> io::Result<Self> {
        let processors = thread::available_parallelism().map_or(1, NonZero::get);
        let inner = Inner {
            shelves,
            novels,
            covers: Memo::new(limits.covers, Vec::len),
            pages: Memo::new(limits.pages, |page| page.as_bytes().len()),
            fitted: Memo::new(limits.fitted, |picture| picture.pixels.len()),
            ahead: Mutex::default(),
            small: Mutex::default(),
            // One of the processors is left to the view.
            room: Room::new(limits.decoded, processors.saturating_sub(1), limits.largest),
            tones: limits.tones,
            learn,
        };
        Ok(Self {
            inner: Arc::new(inner),
            readers: Mutex::default(),
        })
    }

    fn readers(&self) -> MutexGuard<'_, HashMap<ShelfId, Readers<Reading>>> {
        self.readers.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn show(&self, asked: Asked, reply: Box<dyn Reply>) {
        let mut readers = self.readers();
        match self.of(asked.subject.shelf(), &mut readers) {
            Ok(readers) => readers.ask((asked, reply)),
            Err(error) => {
                warn!(%error, "a picture is missing");
                reply.miss(false);
            }
        }
    }

    /// The threads of a shelf, which start with the first picture.
    fn of<'a>(
        &self,
        shelf: ShelfId,
        readers: &'a mut HashMap<ShelfId, Readers<Reading>>,
    ) -> io::Result<&'a Readers<Reading>> {
        Ok(match readers.entry(shelf) {
            Entry::Occupied(readers) => readers.into_mut(),
            Entry::Vacant(place) => {
                place.insert(Readers::open(Reading(Arc::clone(&self.inner)), READERS)?)
            }
        })
    }

    /// Forgets the pictures of a shelf: others may have taken their places.
    pub fn forget(&self, shelf: ShelfId) {
        let inner = &self.inner;
        inner.covers.forget(|(of, _)| *of == shelf);
        inner.pages.forget(|(book, _)| book.shelf == shelf);
        inner.fitted.forget(|(subject, _)| subject.shelf() == shelf);
    }

    /// The reader sees the first of these pages of a book, and will want the others.
    pub fn follow(&self, book: &Key, pages: Range<usize>) {
        if let Ok(shelf) = self.inner.shelves.of(book.shelf) {
            shelf.follow(&book.id, pages);
        }
    }

    /// Reads these pages of a book, at these widths, when there is nothing else to
    /// do; and nothing any more of what was to be read before.
    pub fn prepare(&self, ahead: Option<(Key, Vec<(usize, u32)>)>) {
        let mut readers = self.readers();
        for readers in readers.values() {
            readers.prepare([]);
        }
        let Some((book, pages)) = ahead else {
            self.inner.ahead().clear();
            self.inner.room.rank_again();
            return;
        };
        let kept = pages.iter().map(|(page, _)| (book.clone(), *page));
        *self.inner.ahead() = kept.collect();
        self.inner.room.rank_again();
        match self.of(book.shelf, &mut readers) {
            Ok(readers) => {
                let pages = pages.into_iter();
                readers.prepare(pages.map(|(page, width)| (book.clone(), page, width)));
            }
            Err(error) => warn!(%error, "the next pages are not ready"),
        }
    }
}

impl Read for Reading {
    type Asked = (Asked, Box<dyn Reply>);
    /// A page of a book, and its width.
    type Ahead = (Key, usize, u32);

    fn is_first((asked, _): &Self::Asked) -> bool {
        !matches!(asked.subject, Subject::Cover(..) | Subject::SmallPage(..))
    }

    fn is_wanted((_, reply): &Self::Asked) -> bool {
        reply.is_wanted()
    }

    fn answer(&self, (asked, reply): Self::Asked) {
        let _turn = matches!(asked.subject, Subject::SmallPage(..))
            .then(|| self.0.small.lock().unwrap_or_else(PoisonError::into_inner));
        // The view may have gone on while others had their turn.
        if !reply.is_wanted() {
            return;
        }
        let rank = || {
            let is_wanted = reply.is_wanted();
            let Subject::Page(book, page) = &asked.subject else {
                return is_wanted.then_some(usize::MAX);
            };
            let rank = self.0.rank(book, *page);
            // The view asks again for another part of a page that it goes on showing.
            // One that was passed leaves its thread, even if it is to be prepared.
            if is_wanted {
                rank.or(Some(0))
            } else {
                rank.filter(|rank| *rank == 0)
            }
        };
        match self.0.fitted(&asked, &rank) {
            Ok(picture) => {
                let (top, height) = asked.rows.unwrap_or((0, picture.height));
                let height = height.min(picture.height.saturating_sub(top));
                reply.finish(picture.width, height, &picture.rows(top, height));
            }
            // The view may wait for the same one again by now.
            Err(_) if !reply.is_wanted() => {}
            Err(error) => {
                if !error.is_unwanted() {
                    warn!(%error, "a picture is missing");
                }
                reply.miss(self.0.is_passing(asked.subject.shelf(), &error));
            }
        }
    }

    fn prepare(&self, (book, page, width): Self::Ahead) {
        let key = (Subject::Page(book.clone(), page), width);
        let rank = || self.0.rank(&book, page);
        let ready = self.0.fitted.get(&key, || {
            // Its size may only be known now, and change its place on the screen.
            if rank() == Some(0) {
                let whole = self.0.whole(&book, page, &rank)?;
                return Ok(picture::fit(&whole, width)?);
            }
            let (whole, _place) = self.0.read(&book, page, &rank)?;
            Ok::<_, Error>(picture::fit(&whole, width)?)
        });
        match ready {
            Ok(_) => {}
            Err(error) if error.is_unwanted() => {}
            Err(error) => warn!(%error, page, "a page is not ready"),
        }
    }
}

impl Inner {
    fn ahead(&self) -> MutexGuard<'_, Vec<(Key, usize)>> {
        self.ahead.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// How soon a page comes in the book that is read, from 0 for one that is seen.
    fn rank(&self, book: &Key, page: usize) -> Option<usize> {
        let ahead = self.ahead();
        ahead.iter().position(|(of, it)| (of, *it) == (book, page))
    }

    fn is_passing(&self, shelf: ShelfId, error: &Error) -> bool {
        match error {
            Error::Shelf(error) => {
                let shelf = self.shelves.of(shelf);
                shelf.is_ok_and(|shelf| error.is_passing(&*shelf))
            }
            Error::Picture(_) => false,
        }
    }

    fn read(
        &self,
        book: &Key,
        page: usize,
        rank: &dyn Fn() -> Option<usize>,
    ) -> Result<(DynamicImage, Place<'_>), Error> {
        let shelf = self.shelves.of(book.shelf)?;
        let started = Instant::now();
        let file = shelf.page(&book.id, page, &|| rank().is_some())?;
        let read = started.elapsed();
        let (picture, place) = self.decode(&file, rank)?;
        let all = started.elapsed();
        if all > SLOW {
            let (bytes, waited) = (file.len(), place.waited);
            let decoded = all - read - waited;
            info!(page, bytes, ?read, ?waited, ?decoded, "a page was slow");
        }
        let size = Size {
            width: picture.width(),
            height: picture.height(),
        };
        (self.learn)(book.clone(), page, size);
        Ok((picture, place))
    }

    /// A page that is seen, which is kept to show it at another size.
    fn whole(
        &self,
        book: &Key,
        page: usize,
        rank: &dyn Fn() -> Option<usize>,
    ) -> Result<Arc<DynamicImage>, Error> {
        self.pages.get(&(book.clone(), page), || {
            let whole = self.read(book, page, rank);
            whole.map(|(whole, _)| whole)
        })
    }

    /// The pages that a reader turns fast are passed before their turn comes.
    fn decode(
        &self,
        file: &[u8],
        rank: &dyn Fn() -> Option<usize>,
    ) -> Result<(DynamicImage, Place<'_>), Error> {
        let coded = Coded::read(file, self.room.largest, self.tones)?;
        let place = self.room.enter_in_turn(coded.bytes(), rank);
        let place = place.ok_or(shelf::Error::Unwanted)?;
        Ok((coded.decode(&|| rank().is_some())?, place))
    }

    fn fitted(
        &self,
        asked: &Asked,
        rank: &dyn Fn() -> Option<usize>,
    ) -> Result<Arc<Picture>, Error> {
        let key = (asked.subject.clone(), asked.width);
        match &asked.subject {
            Subject::Text(book, sight) => {
                let page = self.novels.draw(book, *sight, asked.ink, &self.room)?;
                Ok(Arc::new(page))
            }
            Subject::Page(book, page) => self.fitted.get(&key, || {
                let whole = self.whole(book, *page, rank)?;
                if rank().is_none() {
                    return Err(shelf::Error::Unwanted.into());
                }
                Ok(picture::fit(&whole, asked.width)?)
            }),
            Subject::SmallPage(book, page) => self.fitted.get(&key, || {
                let file = self.shelves.of(book.shelf)?.small_page(&book.id, *page)?;
                let (whole, _place) = self.decode(&file, rank)?;
                Ok(picture::fit(&whole, asked.width)?)
            }),
            Subject::Cover(shelf, cover) => self.fitted.get(&key, || {
                let file = self.covers.get(&(*shelf, cover.clone()), || {
                    self.shelves.cover(*shelf, cover, |file| {
                        // What cannot be decoded is told below.
                        picture::lighter(file, &self.room).ok().flatten()
                    })
                })?;
                let (whole, _place) = self.decode(&file, rank)?;
                Ok(picture::fit(&whole, asked.width)?)
            }),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::fs;
    use std::io::{Cursor, Write};
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};

    use super::*;
    use crate::copies::Store;
    use crate::drive::Drives;
    use crate::files;
    use crate::server::Places;
    use crate::shelf::Shelf;
    use crate::state::DRIVES;
    use bathynomos_kit::notes::Notes;

    struct Told(Sender<(u32, u32)>);

    impl Reply for Told {
        fn is_wanted(&self) -> bool {
            true
        }

        fn finish(self: Box<Self>, width: u32, height: u32, _: &[u8]) {
            let _ = self.0.send((width, height));
        }
    }

    #[test]
    fn the_cover_of_a_drive_is_kept_small_until_its_book_is_replaced()
    -> Result<(), Box<dyn std::error::Error>> {
        let (drive, state) = (tempfile::tempdir()?, tempfile::tempdir()?);
        let book = drive.path().join("Blake/Blake T1.cbz");
        fs::create_dir(drive.path().join("Blake"))?;
        let write = |height| -> Result<(), Box<dyn std::error::Error>> {
            let mut page = Cursor::new(Vec::new());
            image::RgbImage::new(1440, height).write_to(&mut page, image::ImageFormat::Png)?;
            let mut file = zip::ZipWriter::new(fs::File::create(&book)?);
            file.start_file("1.png", zip::write::SimpleFileOptions::default())?;
            file.write_all(page.get_ref())?;
            file.finish()?;
            Ok(())
        };
        write(2160)?;
        let drives = Drives::new(DRIVES, Notes::open(state.path().join("places.json"))?);
        drives.show(&[drive.path().to_owned()]);
        let series = drives.latest(None)?.series.remove(0).key.id;
        let places = Places::open(state.path().join("read.json"))?;
        let store = Store::new(state.path().join("books"));
        let drives = drives.keeping(files::covers_of_drives(state.path().join("covers")));
        let shelves = Shelves::new(Arc::new(drives), store, places);

        let room = Room::new(0, 1, 1 << 30);
        let mut read = 0;
        let mut size = || -> Result<_, Box<dyn std::error::Error>> {
            let cover = shelves.cover(DRIVES, &Cover::Series(series.clone()), |file| {
                read += 1;
                picture::lighter(file, &room).ok().flatten()
            })?;
            let (cover, _place) = picture::decode(&cover, &room)?;
            Ok((cover.width(), cover.height(), read))
        };
        assert_eq!(size()?, (720, 1080, 1));
        assert_eq!(size()?, (720, 1080, 1));
        write(1440)?;
        assert_eq!(size()?, (720, 720, 2));
        Ok(())
    }

    /// A book of a drive, and the pages of it that are decoded.
    struct Opened {
        gallery: Gallery,
        book: Key,
        decoded: Receiver<usize>,
        _directories: [tempfile::TempDir; 2],
    }

    fn open_book(pages: usize) -> Result<Opened, Box<dyn std::error::Error>> {
        let (drive, state) = (tempfile::tempdir()?, tempfile::tempdir()?);
        let directory = drive.path().join("Blake");
        fs::create_dir(&directory)?;
        for page in 0..pages {
            image::GrayImage::new(400, 600).save(directory.join(format!("{page}.png")))?;
        }
        let drives = Drives::new(DRIVES, Notes::open(state.path().join("places.json"))?);
        drives.show(&[drive.path().to_owned()]);
        let series = drives.latest(None)?.series;
        let book = drives.details(&series[0].key.id)?.books[0].key.clone();
        let (learns, decoded) = mpsc::channel();
        let shelves = Arc::new(Shelves::new(
            Arc::new(drives),
            Store::new(state.path().join("books")),
            Places::open(state.path().join("read.json"))?,
        ));
        let gallery = Gallery::open(
            Arc::clone(&shelves),
            Arc::new(Novels::new(shelves, state.path().join("counts"))),
            Limits::default(),
            Box::new(move |_, page, _| {
                let _ = learns.send(page);
            }),
        )?;
        Ok(Opened {
            gallery,
            book,
            decoded,
            _directories: [drive, state],
        })
    }

    fn whole_page(book: &Key, page: usize, width: u32) -> Asked {
        Asked {
            subject: Subject::Page(book.clone(), page),
            width,
            rows: None,
            ink: [0; 3],
        }
    }

    #[test]
    fn a_page_that_was_prepared_is_not_read_again() -> Result<(), Box<dyn std::error::Error>> {
        let opened = open_book(3)?;
        let (gallery, book) = (&opened.gallery, &opened.book);
        gallery.prepare(Some((book.clone(), vec![(0, 200), (1, 100)])));
        let mut read = [opened.decoded.recv()?, opened.decoded.recv()?];
        read.sort_unstable();
        assert_eq!(read, [0, 1]);
        let (tells, told) = mpsc::channel();
        for (page, width) in [(0, 200), (1, 100)] {
            gallery.show(whole_page(book, page, width), Box::new(Told(tells.clone())));
        }
        let mut shown = [told.recv()?, told.recv()?];
        shown.sort_unstable();
        assert_eq!(shown, [(100, 150), (200, 300)]);
        // The one that is seen may change its size.
        gallery.show(whole_page(book, 0, 240), Box::new(Told(tells)));
        assert_eq!(told.recv()?, (240, 360));
        let more = opened.decoded.recv_timeout(Duration::ZERO);
        assert_eq!(more, Err(RecvTimeoutError::Timeout));
        Ok(())
    }

    /// Of the pages that are turned one after the other, only the last is still seen.
    struct Turned {
        page: usize,
        /// Of those that are seen with it.
        first: usize,
        seen: Arc<AtomicUsize>,
        tells: Sender<(usize, u32)>,
    }

    impl Reply for Turned {
        fn is_wanted(&self) -> bool {
            self.seen.load(Ordering::Relaxed) == self.first
        }

        fn finish(self: Box<Self>, width: u32, _: u32, _: &[u8]) {
            let _ = self.tells.send((self.page, width));
        }
    }

    #[test]
    fn pages_that_are_turned_fast_do_not_hold_up_the_one_where_the_reader_stops()
    -> Result<(), Box<dyn std::error::Error>> {
        const LAST: usize = 11;
        // The first page of what is seen, and how many are.
        let one_by_one = (0..=LAST).map(|page| (page, 1));
        let by_two = (0..LAST).step_by(2).map(|page| (page, 2));
        let ways: [Vec<_>; 4] = [
            one_by_one.clone().collect(),
            one_by_one.rev().collect(),
            by_two.clone().collect(),
            by_two.rev().collect(),
        ];
        for turns in ways {
            let mut opened = open_book(LAST + 1)?;
            let (gallery, book) = (&mut opened.gallery, &opened.book);
            // A slow processor: nothing is decoded before the reader stops, and then one
            // page at a time.
            let limits = Limits::default();
            let inner = Arc::get_mut(&mut gallery.inner).ok_or("it is used")?;
            inner.room = Room::new(limits.decoded, 1, limits.largest);
            let inner = Arc::clone(&gallery.inner);
            let busy = inner.room.enter(1);
            let seen = Arc::new(AtomicUsize::new(0));
            let (tells, told) = mpsc::channel();
            let mut asked = 0;
            for &(first, count) in &turns {
                seen.store(first, Ordering::Relaxed);
                let ahead = (first..=LAST).take(count + 3);
                *inner.ahead() = ahead.map(|page| (book.clone(), page)).collect();
                inner.room.rank_again();
                for page in first..first + count {
                    let turned = Turned {
                        page,
                        first,
                        seen: Arc::clone(&seen),
                        tells: tells.clone(),
                    };
                    gallery.show(whole_page(book, page, 200), Box::new(turned));
                }
                asked += count as u64;
                let is_settled = |waiting: BTreeMap<u64, usize>| {
                    let mut ranks: Vec<_> = waiting.values().copied().collect();
                    ranks.sort_unstable();
                    waiting.contains_key(&(asked - 1)) && ranks.into_iter().eq(0..count)
                };
                while !is_settled(inner.room.waiting()) {
                    thread::yield_now();
                }
            }
            drop(busy);
            let (stop, count) = turns.last().copied().ok_or("no page")?;
            let mut shown = Vec::new();
            for page in stop..stop + count {
                assert_eq!(opened.decoded.recv()?, page);
                shown.push(told.recv_timeout(Duration::from_secs(10))?);
            }
            shown.sort_unstable();
            assert!(
                shown
                    .into_iter()
                    .eq((stop..stop + count).map(|page| (page, 200)))
            );
        }
        Ok(())
    }

    #[test]
    fn an_address_leads_to_its_picture() -> Result<(), NotAddress> {
        let key = Key {
            shelf: 2,
            id: "1f-2".to_owned(),
        };
        let subjects = [
            Subject::Page(key.clone(), 12),
            Subject::SmallPage(key, 12),
            Subject::Cover(0, Cover::Series("a".to_owned())),
            Subject::Cover(1, Cover::Book("b".to_owned())),
        ];
        for subject in subjects {
            let address = address(&subject);
            let path = address.strip_prefix("image://reader/").ok_or(NotAddress)?;
            let whole: Asked = format!("{path}640").parse()?;
            assert_eq!(
                (&whole.subject, whole.width, whole.rows),
                (&subject, 640, None)
            );
            let part: Asked = format!("{path}640/2048/1024").parse()?;
            assert_eq!(part.rows, Some((2048, 1024)));
        }
        let sight = Sight {
            layout: 7,
            part: 3,
            page: 12,
        };
        let text = Subject::Text(
            Key {
                shelf: 0,
                id: "c".to_owned(),
            },
            sight,
        );
        let address = address(&text);
        let path = address.strip_prefix("image://reader/").ok_or(NotAddress)?;
        let asked: Asked = format!("{path}900/ff8000").parse()?;
        assert_eq!((asked.subject, asked.ink), (text, [255, 128, 0]));
        assert!("page/0/a/1".parse::<Asked>().is_err());
        assert!("film/0/a/1/640".parse::<Asked>().is_err());
        Ok(())
    }
}
