//! Copies the books of a server that the reader wants on this device, one after the
//! other.

use std::io;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Sender};
use std::thread;
use std::time::{Duration, Instant};

use tracing::{debug, warn};

use crate::copies::{Copies, Next};
use crate::novel;
use crate::shelf::{Cover, Error, Pages, Result, Shelf};

/// Told now and then while a book is copied, and each time that one is there, on
/// the thread that copies.
type Tell = Box<dyn Fn(&Copies, Step) + Send>;

/// Often enough to be seen to go on, and no more: the view draws it each time.
const TELL_EVERY: Duration = Duration::from_millis(500);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    UnderWay,
    Book,
}

/// The thread ends with it, after the page that it copies.
pub struct Copier {
    more: Sender<()>,
    is_over: Arc<AtomicBool>,
}

/// Why a book is not copied to its end.
enum Stop {
    /// The reader does not want it any more, or not over this network.
    Unwanted,
    /// The copier is no longer there.
    Closed,
    /// The device has no more room.
    Full,
    Error(Error),
}

impl From<Error> for Stop {
    fn from(error: Error) -> Self {
        match error {
            Error::File(error) if error.kind() == io::ErrorKind::StorageFull => Self::Full,
            Error::Unwanted => Self::Unwanted,
            error => Self::Error(error),
        }
    }
}

struct Work {
    server: Arc<dyn Shelf>,
    copies: Arc<Copies>,
    tell: Tell,
    is_over: Arc<AtomicBool>,
    /// A book that was put off: what is there of its file is kept until it is
    /// copied. One is, for the room that it takes.
    begun: Option<String>,
}

impl Copier {
    pub fn start(server: Arc<dyn Shelf>, copies: Arc<Copies>, tell: Tell) -> io::Result<Self> {
        let is_over = Arc::new(AtomicBool::new(false));
        let mut work = Work {
            server,
            copies,
            tell,
            is_over: Arc::clone(&is_over),
            begun: None,
        };
        let (more, asked) = mpsc::channel();
        thread::Builder::new()
            .name("copier".to_owned())
            .spawn(move || crate::retry::until_done(&asked, || work.copy_all()))?;
        Ok(Self { more, is_over })
    }

    /// There are other books to copy.
    pub fn wake(&self) {
        // The thread lasts as long as this.
        let _ = self.more.send(());
    }
}

impl Drop for Copier {
    fn drop(&mut self) {
        self.is_over.store(true, Ordering::Relaxed);
    }
}

impl Work {
    fn is_over(&self) -> bool {
        self.is_over.load(Ordering::Relaxed)
    }

    /// False when something is left for later.
    fn copy_all(&mut self) -> bool {
        // The server that does not give two books in a row gives none.
        let mut has_failed = false;
        let mut put_off = None;
        let (server, copies) = (Arc::clone(&self.server), Arc::clone(&self.copies));
        loop {
            if let Some(book) = self.begun.take_if(|book| !copies.awaits(book)) {
                server.close(&book);
            }
            let Some(next) = copies.next() else {
                return true;
            };
            let Next { series, book, .. } = &next;
            if copies.is_full() || put_off.as_ref() == Some(book) {
                return false;
            }
            let copied = self.copy(&*server, &copies, &next);
            let is_later = matches!(&copied, Err(Stop::Error(error)) if error.is_passing(&*server));
            if is_later && self.begun.is_none() {
                self.begun = Some(book.clone());
            }
            let is_begun = self.begun.as_ref() == Some(book);
            if !is_later || !is_begun {
                server.close(book);
            }
            if !is_later && is_begun {
                self.begun = None;
            }
            match copied {
                Ok(()) | Err(Stop::Unwanted) => {}
                Err(Stop::Closed) => return true,
                Err(Stop::Full) => {
                    if let Some(book) = self.begun.take() {
                        server.close(&book);
                    }
                    copies.stop_for_room();
                    (self.tell)(&copies, Step::Book);
                    return false;
                }
                Err(Stop::Error(error)) => {
                    warn!(%error, "a book is not copied");
                    if is_later {
                        copies.put_off(book);
                        put_off = Some(book.clone());
                    } else if let Err(error) = copies.fail(series, book) {
                        warn!(%error, "this book will be tried again");
                    }
                }
            }
            if is_later && has_failed {
                return false;
            }
            has_failed = is_later;
            (self.tell)(&copies, Step::Book);
            if self.is_over() {
                return true;
            }
        }
    }

    fn copy(
        &self,
        server: &dyn Shelf,
        copies: &Copies,
        next: &Next,
    ) -> std::result::Result<(), Stop> {
        let Next { series, book, .. } = next;
        // Held first: one that is not to be copied from now on is closed.
        server.hold(book);
        if !copies.reach(book, 0) {
            return Err(Stop::Unwanted);
        }
        if next.is_novel {
            (self.tell)(copies, Step::UnderWay);
            // What is not a novel would be kept for good.
            novel::open(server.novel(book)?)?;
            copies.put_novel(book, &mut *server.novel(book)?)?;
            copy_covers(server, copies, next)?;
            return Ok(copies.finish(series, book, novel::PAGES)?);
        }
        let pages = pages(server, book)?;
        copies.begin(book, &pages)?;
        copy_covers(server, copies, next)?;
        let mut told: Option<Instant> = None;
        let mut index = 0;
        while index < pages.sizes.len() {
            if copies.has_page(book, index) {
                index += 1;
                continue;
            }
            if !copies.reach(book, index) {
                return Err(Stop::Unwanted);
            }
            if self.is_over() {
                return Err(Stop::Closed);
            }
            if told.is_none_or(|told| told.elapsed() > TELL_EVERY) {
                told = Some(Instant::now());
                (self.tell)(copies, Step::UnderWay);
            }
            let page = match copies.page_that_is_read(book, index) {
                Some(page) => page,
                None if !copies.way.is_clear_within(TELL_EVERY) => continue,
                None => server.page(book, index, &|| !self.is_over())?,
            };
            let page = checked(page)?;
            copies.put_page(book, index, &page)?;
            index += 1;
        }
        Ok(copies.finish(series, book, pages.sizes.len())?)
    }
}

fn copy_covers(server: &dyn Shelf, copies: &Copies, next: &Next) -> Result<()> {
    for cover in [
        Cover::Series(next.series.clone()),
        Cover::Book(next.book.clone()),
    ] {
        if !copies.has_cover(&cover) {
            let picture = server.cover(&cover);
            match picture.and_then(checked) {
                Ok(picture) => copies.put_cover(&cover, &picture)?,
                Err(error) if error.is_passing(server) => return Err(error),
                // It is read as well without it.
                Err(error) => debug!(%error, "a book has no cover"),
            }
        }
    }
    Ok(())
}

/// What is not a picture would be kept for good.
fn checked(picture: Vec<u8>) -> Result<Vec<u8>> {
    match image::guess_format(&picture) {
        Ok(_) => Ok(picture),
        Err(error) => Err(Error::Damaged(error.to_string())),
    }
}

fn pages(server: &dyn Shelf, book: &str) -> Result<Pages> {
    let pages = Pages {
        // Each page is in a file of its own once it is copied.
        in_order: false,
        ..server.pages(book)?
    };
    if pages.sizes.is_empty() {
        return Err(Error::Damaged("there is no page in it".to_owned()));
    }
    Ok(pages)
}
