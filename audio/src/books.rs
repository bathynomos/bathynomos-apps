//! What is known of the books: their chapters, and where the listener is in each.

use std::collections::{BTreeMap, HashMap};
use std::io;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use bathynomos_audio_core::book::{Book, Bookmark, Place};
use bathynomos_kit::files;
use jiff::Timestamp;

use crate::library::Album;
use crate::marks;
use crate::records::Records;

/// By the identifiers of the books in the records.
#[derive(Default)]
pub struct Books {
    books: HashMap<String, Known>,
    bookmarks: BTreeMap<String, Bookmark>,
}

struct Known {
    book: Arc<Book>,
    chapters: Chapters,
}

/// Whether they were looked for in the files.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Chapters {
    NotRead,
    Awaited,
    Read,
}

impl Books {
    /// The bookmarks are kept in `file`.
    pub fn open(file: &Path) -> io::Result<Self> {
        Ok(Self {
            books: HashMap::new(),
            bookmarks: files::read_undamaged(file)?.unwrap_or_default(),
        })
    }

    /// These are the books that there are. What was read of them still holds.
    pub fn renew(&mut self, records: &Records) {
        let mut before = std::mem::take(&mut self.books);
        let books = records.books().iter().map(|album| {
            let files = album.songs.iter().map(|song| &song.id);
            let known = before.remove(&album.id).filter(|known| {
                let known = known.book.files().iter().map(|file| &file.id);
                known.eq(files)
            });
            let known = known.unwrap_or_else(|| Known {
                book: Arc::new(marks::plain_book_of(album)),
                chapters: Chapters::NotRead,
            });
            (album.id.clone(), known)
        });
        self.books = books.collect();
    }

    pub fn of(&self, album: &Album) -> Option<&Arc<Book>> {
        self.books.get(&album.id).map(|known| &known.book)
    }

    /// Whether its chapters are still to be looked for in its files. They are awaited from
    /// then on.
    pub fn await_chapters(&mut self, album: &Album) -> bool {
        let known = self.books.get_mut(&album.id);
        let known = known.filter(|it| it.chapters == Chapters::NotRead);
        known.is_some_and(|known| {
            known.chapters = Chapters::Awaited;
            true
        })
    }

    /// The chapters of a book were read in its files, or in some of them: the others are
    /// looked for again the next time.
    pub fn learn(&mut self, id: String, book: Arc<Book>, is_whole: bool) {
        let chapters = if is_whole {
            Chapters::Read
        } else {
            Chapters::NotRead
        };
        self.books.insert(id, Known { book, chapters });
    }

    pub fn bookmark(&self, album: &Album) -> Option<Bookmark> {
        self.bookmarks.get(&album.id).cloned()
    }

    pub fn keep(&mut self, id: &str, bookmark: Bookmark) {
        self.bookmarks.insert(id.to_owned(), bookmark);
    }

    /// What is to be written of them.
    pub fn bookmarks(&self) -> &BTreeMap<String, Bookmark> {
        &self.bookmarks
    }

    /// The listener has heard it all, or none of it.
    pub fn mark(&mut self, album: &Album, is_finished: bool) {
        let place = Place {
            file: album.id.clone(),
            at: Duration::ZERO,
            is_finished,
            heard: Timestamp::now(),
        };
        let speed = self.bookmark(album).map_or(1.0, |it| it.speed);
        self.keep(&album.id, Bookmark { place, speed });
    }

    pub fn is_finished(&self, album: &Album) -> bool {
        let bookmark = self.bookmark(album);
        bookmark.is_some_and(|it| it.place.is_finished)
    }

    /// How much of it was heard, if the listener is somewhere in it.
    pub fn heard(&self, album: &Album) -> Option<Duration> {
        let place = self.bookmark(album)?.place;
        let heard = self.of(album)?.heard(&place)?;
        (!place.is_finished && heard > Duration::ZERO).then_some(heard)
    }

    /// The places in the records of those that the listener is in, the last one first.
    pub fn under_way(&self, records: &Records) -> Vec<usize> {
        let books = records.books().iter().enumerate();
        let mut under_way: Vec<_> = books
            .filter(|(_, album)| self.heard(album).is_some())
            .filter_map(|(place, album)| Some((self.bookmark(album)?.place.heard, place)))
            .collect();
        under_way.sort_by(|one, other| other.cmp(one));
        under_way.into_iter().map(|(_, place)| place).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::{Kind, Song};
    use crate::track::test::track;

    fn records(books: &[&str]) -> Records {
        let files = books.iter().map(|book| {
            track(Song {
                id: (*book).into(),
                kind: Kind::Book,
                album: Some((*book).into()),
                length: Duration::from_secs(100),
                ..Song::default()
            })
        });
        Records::new(files.collect(), &[])
    }

    #[test]
    fn the_books_under_way_come_back_the_last_one_first() {
        let mut books = Books::default();
        let records = records(&["a", "b", "c", "d"]);
        books.renew(&records);
        let mut stop = |id: &str, at, hour| {
            let place = Place {
                file: id.into(),
                at: Duration::from_secs(at),
                is_finished: false,
                heard: Timestamp::constant(i64::from(3600 * hour), 0),
            };
            books.keep(id, Bookmark { place, speed: 1.0 });
        };
        stop("a", 50, 1);
        stop("b", 50, 2);
        stop("c", 0, 3);
        assert_eq!(books.under_way(&records), [1, 0]);
        books.mark(&records.books()[1], true);
        assert_eq!(books.under_way(&records), [0]);
        assert!(books.is_finished(&records.books()[1]));
        books.mark(&records.books()[1], false);
        assert_eq!(books.under_way(&records), [0]);
        assert!(!books.is_finished(&records.books()[1]));
    }

    #[test]
    fn a_book_is_read_once() {
        let mut books = Books::default();
        let before = records(&["a"]);
        books.renew(&before);
        let album = &before.books()[0];
        let book = Arc::new(marks::plain_book_of(album));
        assert!(books.await_chapters(album));
        assert!(!books.await_chapters(album));
        books.learn("a".into(), Arc::clone(&book), false);
        assert!(books.await_chapters(album));
        books.learn("a".into(), book, true);
        books.renew(&records(&["a", "b"]));
        assert!(!books.await_chapters(album));
    }
}
