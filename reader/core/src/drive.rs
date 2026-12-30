//! The books on the drives plugged into the console: a directory with some in it is
//! a series.

mod inside;

use std::collections::BTreeMap;
use std::collections::btree_map::Entry;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant, UNIX_EPOCH};

use bathynomos_kit::covers::AccountCovers;
use bathynomos_kit::files;
use bathynomos_kit::mounts::Mounts;
use bathynomos_kit::notes::Notes;
use jiff::Timestamp;
use tracing::{error, warn};
use uuid::Uuid;

use crate::archive::{self, Archive, Source};
use crate::naming::{self, Heading, Name};
use crate::shelf::{
    self, Book, Category, Cover, Details, Error, Key, Kind, Pages, Part, Progress, Result, Series,
    Shelf, ShelfId,
};

pub use inside::Inside;

/// How far below the drive a book may be.
const DEEPEST: usize = 8;
/// How many series the home screen shows at most.
const ROW: usize = 20;
/// How long the reading of the books may go on before what they tell is kept.
const KEEPING: Duration = Duration::from_secs(5);

/// A directory with books, or a single one.
#[derive(Debug, Clone)]
struct Folder {
    heading: Heading,
    books: Vec<FileBook>,
    /// `None` when nothing tells.
    kind: Option<Kind>,
}

#[derive(Debug, Clone)]
struct FileBook {
    id: String,
    path: PathBuf,
    /// Its path on the drive.
    within: PathBuf,
    name: Name,
    added: Option<Timestamp>,
}

/// What is on all the drives, the series by their ids.
type Folders = BTreeMap<String, Folder>;

/// The books that are read or waited for, by their ids, and their files once they
/// are open: the pages are asked for one after the other.
type Held = BTreeMap<String, Option<(PathBuf, Archive)>>;

pub struct Drives {
    shelf: ShelfId,
    folders: Mutex<Arc<Folders>>,
    /// As the directories have them.
    found: Mutex<Folders>,
    /// What the books tell, by their ids, where the application wants it.
    insides: Option<Mutex<Notes<Inside>>>,
    held: Mutex<Held>,
    /// Where the reader is in each book.
    places: Mutex<Notes<Place>>,
    /// Where the covers are kept, if they are.
    covers: Option<Arc<AccountCovers>>,
}

/// As [`Progress`], in the file that keeps it.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Place {
    page: usize,
    pages: usize,
    finished: bool,
    at: Option<jiff::Timestamp>,
    /// In a novel.
    #[serde(default)]
    spot: Option<shelf::Spot>,
}

fn lock<T>(shared: &Mutex<T>) -> MutexGuard<'_, T> {
    shared.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Drives {
    pub fn new(shelf: ShelfId, places: Notes<Place>) -> Self {
        Self {
            shelf,
            folders: Mutex::default(),
            found: Mutex::default(),
            insides: None,
            held: Mutex::default(),
            places: Mutex::new(places),
            covers: None,
        }
    }

    pub fn keeping(self, covers: Option<Arc<AccountCovers>>) -> Self {
        Self { covers, ..self }
    }

    /// Puts the books in series by what they tell too, once [`Self::read_inside`] has
    /// read it. Those that came last are then the latest.
    pub fn reading_inside(self, insides: Notes<Inside>) -> Self {
        Self {
            insides: Some(Mutex::new(insides)),
            ..self
        }
    }

    /// Shows what is in these directories, and nothing else.
    pub fn show(&self, roots: &[PathBuf]) {
        let mut folders = Folders::new();
        for root in roots {
            find(root, root, 0, &mut folders);
        }
        *lock(&self.found) = folders;
        self.arrange();
        // A drive that is unplugged is not held.
        lock(&self.held).values_mut().for_each(|file| *file = None);
    }

    fn arrange(&self) {
        let found = lock(&self.found);
        let folders = match &self.insides {
            Some(insides) => inside::arranged(&found, &lock(insides).all()),
            None => found.clone(),
        };
        *lock(&self.folders) = Arc::new(folders);
    }

    /// Opens the books that are not known yet; false when there was none. It may take
    /// long. Afterwards a series may have another key: they are to be listed again.
    pub fn read_inside(&self) -> bool {
        let Some(insides) = &self.insides else {
            return false;
        };
        let keep = || {
            let (file, notes) = lock(insides).copy();
            if let Err(error) = files::keep(&file, &notes) {
                error!(%error, "what the books tell is not kept");
            }
        };
        let mut kept = Instant::now();
        let found = lock(&self.found).clone();
        let mut has_new = false;
        for book in inside::to_read(&found) {
            // It may be gone since.
            let Ok(Some(version)) = version(&book.path) else {
                continue;
            };
            let known = lock(insides).of(&book.id);
            if known.is_some_and(|it| it.version == version && it.format == inside::FORMAT) {
                continue;
            }
            let about = match Archive::open(&book.path).and_then(|mut it| it.about()) {
                Ok(about) => about,
                // It may be read another time.
                Err(Error::File(error)) => {
                    warn!(%error, "a book was not read");
                    continue;
                }
                Err(error) => {
                    warn!(%error, "a book tells nothing about itself");
                    archive::About::default()
                }
            };
            let inside = Inside {
                version,
                format: inside::FORMAT,
                title: about.title,
                authors: about.authors,
                series: about.series,
                number: about.number,
                flow: about.flow,
            };
            lock(insides).put(&book.id, Some(inside));
            has_new = true;
            if kept.elapsed() > KEEPING {
                keep();
                kept = Instant::now();
            }
        }
        if has_new {
            self.arrange();
            keep();
        }
        has_new
    }

    /// Follows the drives, and calls `changed` each time that one came or went,
    /// with whether any is plugged in, until it returns false.
    pub fn follow(
        self: Arc<Self>,
        changed: impl Fn(bool) -> bool + Send + 'static,
    ) -> io::Result<()> {
        let mut mounts = Mounts::open()?;
        thread::Builder::new()
            .name("drives".to_owned())
            .spawn(move || {
                loop {
                    let drives = mounts.drives();
                    self.show(&drives);
                    if !changed(!drives.is_empty()) {
                        return;
                    }
                    if let Err(error) = mounts.wait() {
                        error!(%error, "the drives are not followed any more");
                        return;
                    }
                }
            })?;
        Ok(())
    }

    fn folders(&self) -> Arc<Folders> {
        Arc::clone(&lock(&self.folders))
    }

    fn key(&self, id: &str) -> Key {
        Key {
            shelf: self.shelf,
            id: id.to_owned(),
        }
    }

    fn series(&self, id: &str, folder: &Folder) -> Series {
        let places = lock(&self.places);
        let is_unread = |book: &&FileBook| !places.of(&book.id).is_some_and(|it| it.finished);
        let Heading {
            title,
            authors,
            edition,
            year,
        } = folder.heading.clone();
        Series {
            key: self.key(id),
            title,
            authors,
            edition,
            year,
            unread: Some(folder.books.iter().filter(is_unread).count()),
            books: Some(folder.books.len()),
            kind: folder.kind,
            added: folder.books.iter().filter_map(|book| book.added).max(),
            read: folder
                .books
                .iter()
                .filter_map(|book| places.of(&book.id)?.at)
                .max(),
        }
    }

    fn books(&self, id: &str, folder: &Folder) -> Vec<Book> {
        let places = lock(&self.places);
        let books = folder.books.iter().map(|book| {
            let place = places.of(&book.id);
            Book {
                key: self.key(&book.id),
                series: self.key(id),
                series_title: folder.heading.title.clone(),
                name: book.name.clone(),
                is_novel: archive::is_novel(&book.path),
                pages: place.as_ref().map_or(0, |place| place.pages),
                progress: place.map_or_else(Progress::default, |place| Progress {
                    page: place.page,
                    finished: place.finished,
                    at: place.at,
                    spot: place.spot,
                }),
                mark: None,
                left_here: None,
                series_read: None,
            }
        });
        books.collect()
    }

    fn all_series(&self) -> Vec<Series> {
        let folders = self.folders();
        let mut series: Vec<Series> = folders
            .iter()
            .map(|(id, folder)| self.series(id, folder))
            .collect();
        series.sort_by(|a, b| naming::title_order(&a.title, &b.title).then(a.year.cmp(&b.year)));
        series
    }

    fn path(&self, id: &str) -> Result<PathBuf> {
        let folders = self.folders();
        let mut books = folders.values().flat_map(|folder| &folder.books);
        let book = books.find(|book| book.id == id).ok_or(Error::Gone)?;
        Ok(book.path.clone())
    }

    /// The book whose first page is this cover.
    fn path_of_cover(&self, of: &Cover) -> Result<PathBuf> {
        match of {
            Cover::Book(id) => self.path(id),
            Cover::Series(id) => {
                let folders = self.folders();
                let folder = folders.get(id).ok_or(Error::Gone)?;
                let first = folder.books.first().ok_or(Error::Gone)?;
                Ok(first.path.clone())
            }
        }
    }

    /// The file of a cover, which is kept as `lighten` makes it smaller; without that
    /// it is not kept.
    pub fn kept_cover(
        &self,
        of: &Cover,
        lighten: impl FnOnce(&[u8]) -> Option<Vec<u8>>,
    ) -> Result<Vec<u8>> {
        let path = self.path_of_cover(of)?;
        let Some((covers, name)) = self.covers.as_ref().zip(version(&path)?) else {
            return first_page(&path);
        };
        if let Some(cover) = covers.kept(&name) {
            return Ok(cover);
        }
        let page = first_page(&path)?;
        let Some(cover) = lighten(&page) else {
            return Ok(page);
        };
        // The book may have been replaced while it was read.
        if version(&path)?.is_some_and(|now| now == name) {
            covers.put(&name, &cover);
        }
        Ok(cover)
    }

    /// Does something with a book. Only the one that is read stays open: a drive
    /// that nobody reads from can be unmounted.
    fn with<T>(&self, id: &str, act: impl FnOnce(&mut Archive) -> Result<T>) -> Result<T> {
        let mut held = lock(&self.held);
        let path = self.path(id)?;
        match held.get_mut(id) {
            Some(Some((known, archive))) if *known == path => act(archive),
            _ => {
                drop(held);
                act(&mut Archive::open(&path)?)
            }
        }
    }
}

/// When a file came where it is, as far as the drive tells: a copy may keep the day it
/// was written, so that this is not asked for.
fn added(file: &Path) -> Option<Timestamp> {
    let about = fs::metadata(file).ok()?;
    let created = about.created().ok().and_then(|it| it.try_into().ok());
    #[cfg(unix)]
    let created = created.or_else(|| {
        use std::os::unix::fs::MetadataExt;
        // Linux tells when a file was made since 4.11 only.
        let nanoseconds =
            i128::from(about.ctime()) * 1_000_000_000 + i128::from(about.ctime_nsec());
        Timestamp::from_nanosecond(nanoseconds).ok()
    });
    created
}

/// Tells the file of a book from another that takes its place. Not a directory of
/// pictures, which may change without a sign.
fn version(book: &Path) -> Result<Option<String>> {
    let about = fs::metadata(book)?;
    if about.is_dir() {
        return Ok(None);
    }
    let written = about.modified()?.duration_since(UNIX_EPOCH);
    let written = written.unwrap_or_default().as_nanos();
    let path = book.display();
    Ok(Some(format!("{path} {} {written}", about.len())))
}

fn first_page(book: &Path) -> Result<Vec<u8>> {
    Archive::open(book)?.page(0)?.picture()
}

/// Adds the books under `directory`, on the drive at `root`.
fn find(root: &Path, directory: &Path, depth: usize, folders: &mut Folders) {
    let entries = match fs::read_dir(directory) {
        Ok(entries) => entries,
        Err(error) => {
            warn!(%error, "a directory of the drive cannot be read");
            return;
        }
    };
    let mut books = Vec::new();
    let mut directories = Vec::new();
    for path in entries.filter_map(|entry| Some(entry.ok()?.path())) {
        if archive::is_hidden(&name_of(&path)) {
            continue;
        }
        // A link could lead back to where it is.
        let Ok(kind) = path.symlink_metadata().map(|it| it.file_type()) else {
            continue;
        };
        if kind.is_dir() {
            directories.push(path);
        } else if kind.is_file() && archive::is_book(&path) {
            books.push(path);
        }
    }
    // Chapters are often directories of pictures.
    let (chapters, directories): (Vec<_>, Vec<_>) = directories
        .into_iter()
        .partition(|directory| holds_only_pictures(directory));
    books.extend(chapters);
    if !books.is_empty() {
        add(root, directory, books, folders);
    }
    if depth < DEEPEST {
        for directory in directories {
            find(root, &directory, depth + 1, folders);
        }
    }
}

/// Whether a directory is a chapter by itself. Photos have the names that a
/// camera gives, and no number that starts at the first pages.
fn holds_only_pictures(directory: &Path) -> bool {
    let Ok(entries) = fs::read_dir(directory) else {
        return false;
    };
    let mut pictures = 0;
    let mut first = usize::MAX;
    for path in entries.filter_map(|entry| Some(entry.ok()?.path())) {
        let name = name_of(&path);
        if archive::is_hidden(&name) {
            continue;
        }
        if !archive::is_picture(&path) {
            return false;
        }
        pictures += 1;
        first = first.min(last_number(&name).unwrap_or(usize::MAX));
    }
    pictures > 1 && first <= 1
}

fn last_number(name: &str) -> Option<usize> {
    let stem = name.rsplit_once('.').map_or(name, |(stem, _)| stem);
    let start = stem.trim_end_matches(|c: char| c.is_ascii_digit()).len();
    stem.get(start..)?.parse().ok()
}

fn add(root: &Path, directory: &Path, mut books: Vec<PathBuf>, folders: &mut Folders) {
    books.sort_by(|a, b| archive::in_order(a, b));
    let within = |path: &Path| path.strip_prefix(root).unwrap_or(path).to_owned();
    let book = |path: PathBuf, series: &str| FileBook {
        id: id_of(&within(&path)),
        within: within(&path),
        name: Name::read(&title_of(&path), series),
        added: added(&path),
        path,
    };
    if directory == root {
        // Beside one another, they have nothing in common.
        for path in books {
            let title = title_of(&path);
            let folder = Folder {
                books: vec![book(path.clone(), &title)],
                heading: Heading::read(&title),
                kind: None,
            };
            put(folders, id_of_one(&id_of(&within(&path))), folder);
        }
        return;
    }
    let name = name_of(directory);
    let mut heading = Heading::read(&name);
    let years = books.iter().map(|path| Heading::read(&title_of(path)).year);
    heading.year = heading.year.or(years.flatten().min());
    let books = books.into_iter().map(|path| book(path, &name));
    let folder = Folder {
        books: books.collect(),
        heading,
        kind: None,
    };
    put(folders, id_of(&within(directory)), folder);
}

/// The id of a book, or of a directory, by its path on the drive: the same on any
/// console, wherever the drive is.
fn id_of(within: &Path) -> String {
    Uuid::new_v5(&Uuid::NAMESPACE_URL, within.as_os_str().as_encoded_bytes()).to_string()
}

/// The id of the series of a book that is alone.
fn id_of_one(book: &str) -> String {
    format!("s-{book}")
}

/// A series may be on two drives, with books on each. A book that is on both is
/// the same.
fn put(folders: &mut Folders, id: String, folder: Folder) {
    let known = match folders.entry(id) {
        Entry::Vacant(entry) => {
            entry.insert(folder);
            return;
        }
        Entry::Occupied(entry) => &mut entry.into_mut().books,
    };
    for book in folder.books {
        if known.iter().all(|it| it.id != book.id) {
            known.push(book);
        }
    }
    known.sort_by(|a, b| {
        archive::in_order(Path::new(&name_of(&a.path)), Path::new(&name_of(&b.path)))
    });
}

fn name_of(path: &Path) -> String {
    let name = path.file_name().unwrap_or_default();
    name.to_string_lossy().into_owned()
}

/// The name of a file without its extension; a directory may have a point in
/// its own.
fn title_of(path: &Path) -> String {
    if archive::is_book(path) {
        let stem = path.file_stem().unwrap_or_default();
        return stem.to_string_lossy().into_owned();
    }
    name_of(path)
}

impl Shelf for Drives {
    fn libraries(&self) -> Result<Vec<Category>> {
        Ok(Vec::new())
    }

    fn started(&self) -> Result<Vec<Book>> {
        let folders = self.folders();
        let all = folders.iter().map(|(id, folder)| Details {
            series: self.series(id, folder),
            authors: Vec::new(),
            genres: Vec::new(),
            summary: String::new(),
            flow: None,
            books: self.books(id, folder),
        });
        Ok(shelf::started(all))
    }

    fn latest(&self, _: Option<&Category>) -> Result<Part> {
        let mut part = self.all(None, 0)?;
        if self.insides.is_some() {
            part.series.sort_by_key(|it| std::cmp::Reverse(it.added));
        }
        part.more = part.series.len() > ROW;
        part.series.truncate(ROW);
        Ok(part)
    }

    fn all(&self, _: Option<&Category>, _: usize) -> Result<Part> {
        Ok(Part {
            series: self.all_series(),
            more: false,
        })
    }

    fn search(&self, words: &str) -> Result<Vec<Series>> {
        Ok(shelf::with_words(self.all_series(), words))
    }

    fn details(&self, id: &str) -> Result<Details> {
        let folders = self.folders();
        let folder = folders.get(id).ok_or(Error::Gone)?;
        let first = folder.books.first().ok_or(Error::Gone)?;
        // One damaged book does not hide the others.
        let about = Archive::open(&first.path).and_then(|mut book| book.about());
        let about = about.unwrap_or_else(|error| {
            warn!(%error, "a book tells nothing about itself");
            archive::About::default()
        });
        let mut series = self.series(id, folder);
        series.year = about.year.or(series.year);
        Ok(Details {
            authors: series.made_by(about.authors),
            series,
            genres: about.genres,
            summary: about.summary,
            flow: about.flow,
            books: self.books(id, folder),
        })
    }

    fn pages(&self, book: &str) -> Result<Pages> {
        let path = self.path(book)?;
        let mut archive = Archive::open(&path)?;
        let pages = archive.describe()?;
        // It may have been given up in the meantime, or its drive unplugged.
        let mut held = lock(&self.held);
        if let Some(file) = held.get_mut(book)
            && self.path(book).is_ok_and(|now| now == path)
        {
            *file = Some((path, archive));
        }
        Ok(pages)
    }

    fn novel(&self, book: &str) -> Result<Box<dyn Source>> {
        Ok(Box::new(fs::File::open(self.path(book)?)?))
    }

    fn page(&self, book: &str, index: usize, _is_wanted: &dyn Fn() -> bool) -> Result<Vec<u8>> {
        self.with(book, |archive| archive.page(index))?.picture()
    }

    fn cover(&self, of: &Cover) -> Result<Vec<u8>> {
        first_page(&self.path_of_cover(of)?)
    }

    fn mark(&self, book: &str, progress: Progress) -> Result<()> {
        if progress == Progress::default() {
            lock(&self.places).forget(book)?;
            return Ok(());
        }
        let pages = self.with(book, Archive::page_count)?;
        let place = Place {
            page: progress.page,
            pages,
            finished: progress.finished,
            at: progress.at,
            spot: progress.spot,
        };
        lock(&self.places).keep(book, place)?;
        Ok(())
    }

    fn hold(&self, book: &str) {
        lock(&self.held).entry(book.to_owned()).or_default();
    }

    /// The drive of the book can be unmounted then.
    fn close(&self, book: &str) {
        lock(&self.held).remove(book);
    }
}

#[cfg(test)]
mod tests {
    use std::io::Write;

    use super::*;
    use crate::files;
    use crate::naming::Kind;

    type TestResult = std::result::Result<(), Box<dyn std::error::Error>>;

    /// A picture without colours, whose bytes are enough for its size.
    fn picture(width: u32, height: u32) -> image::ImageResult<Vec<u8>> {
        let mut file = io::Cursor::new(Vec::new());
        image::GrayImage::new(width, height).write_to(&mut file, image::ImageFormat::Png)?;
        Ok(file.into_inner())
    }

    fn write_book(path: &Path, pages: &[(&str, u32)]) -> TestResult {
        fs::create_dir_all(path.parent().ok_or("no directory")?)?;
        let mut book = zip::ZipWriter::new(fs::File::create(path)?);
        for (name, width) in pages {
            book.start_file(*name, zip::write::SimpleFileOptions::default())?;
            book.write_all(&picture(*width, 30)?)?;
        }
        book.finish()?;
        Ok(())
    }

    /// A comic of one page that tells about itself.
    fn write_told(path: &Path, about: &str) -> TestResult {
        fs::create_dir_all(path.parent().ok_or("no directory")?)?;
        let mut book = zip::ZipWriter::new(fs::File::create(path)?);
        for (name, inside) in [("ComicInfo.xml", about.into()), ("1.png", picture(20, 30)?)] {
            book.start_file(name, zip::write::SimpleFileOptions::default())?;
            book.write_all(&inside)?;
        }
        book.finish()?;
        Ok(())
    }

    fn drives(root: &Path, state: &Path) -> io::Result<Drives> {
        let drives = Drives::new(0, Notes::open(state.join("places.json"))?);
        drives.show(&[root.to_owned()]);
        Ok(drives)
    }

    #[test]
    fn the_cover_of_a_directory_is_not_kept() -> TestResult {
        let (drive, state) = (tempfile::tempdir()?, tempfile::tempdir()?);
        let chapter = drive.path().join("Blake/Chapter 1");
        fs::create_dir_all(&chapter)?;
        for page in ["1.png", "2.png"] {
            fs::write(chapter.join(page), picture(20, 30)?)?;
        }
        let kept = state.path().join("covers");
        let drives = drives(drive.path(), state.path())?;
        let drives = drives.keeping(files::covers_of_drives(kept.clone()));
        let series = drives.latest(None)?.series.remove(0).key.id;
        let cover = || drives.kept_cover(&Cover::Series(series.clone()), |file| Some(file.into()));
        assert_eq!(cover()?, picture(20, 30)?);
        fs::write(chapter.join("1.png"), picture(40, 30)?)?;
        assert_eq!(cover()?, picture(40, 30)?);
        assert_eq!(fs::read_dir(kept)?.count(), 0);
        Ok(())
    }

    #[test]
    fn a_drive_is_held_only_while_a_book_is_read() -> TestResult {
        let (drive, state) = (tempfile::tempdir()?, tempfile::tempdir()?);
        write_book(&drive.path().join("Blake/Blake T1.cbz"), &[("1.png", 20)])?;
        let drives = drives(drive.path(), state.path())?;
        let series = drives.latest(None)?.series[0].key.id.clone();
        let book = drives.details(&series)?.books[0].key.id.clone();
        let is_held = || lock(&drives.held).values().any(Option::is_some);
        drives.cover(&Cover::Series(series))?;
        drives.cover(&Cover::Book(book.clone()))?;
        assert!(!is_held());
        drives.pages(&book)?;
        assert!(!is_held());
        drives.hold(&book);
        drives.pages(&book)?;
        assert!(is_held());
        // A page that is read late does not open it again.
        drives.close(&book);
        drives.page(&book, 0, &|| true)?;
        assert!(!is_held());
        Ok(())
    }

    #[test]
    fn a_series_may_be_on_two_drives() -> TestResult {
        let (first, second, state) = (
            tempfile::tempdir()?,
            tempfile::tempdir()?,
            tempfile::tempdir()?,
        );
        for (drive, number) in [(&first, 1), (&first, 3), (&second, 1), (&second, 2)] {
            let path = drive.path().join(format!("Naruto/Naruto T0{number}.cbz"));
            write_book(&path, &[("1.png", 20)])?;
        }
        let drives = Drives::new(0, Notes::open(state.path().join("places.json"))?);
        drives.show(&[first.path().to_owned(), second.path().to_owned()]);
        let series = drives.latest(None)?.series;
        assert_eq!(series.len(), 1);
        let books = drives.details(&series[0].key.id)?.books;
        let numbers: Vec<&str> = books.iter().map(|book| &*book.name.number).collect();
        assert_eq!(numbers, ["1", "2", "3"]);
        Ok(())
    }

    #[test]
    fn a_directory_of_books_is_a_series() -> TestResult {
        let (drive, state) = (tempfile::tempdir()?, tempfile::tempdir()?);
        let root = drive.path();
        for number in [1, 2, 10] {
            let file = root.join(format!("Comics/Blake/Blake T{number}.cbz"));
            write_book(&file, &[("p2.png", 40), ("p10.png", 20), ("p1.png", 20)])?;
        }
        write_book(&root.join("Alone (2020).cbz"), &[("1.png", 20)])?;
        for (name, count) in [("Scans/Chapter 1/01.png", 2), ("Holidays/IMG_2031.png", 2)] {
            let first = root.join(name);
            fs::create_dir_all(first.parent().ok_or("no directory")?)?;
            for index in 0..count {
                let name = name_of(&first).replace("1.png", &format!("{}.png", index + 1));
                fs::write(first.with_file_name(name), picture(20, 30)?)?;
            }
        }
        fs::write(root.join("Comics/Blake/._Blake T1.cbz"), "not a book")?;

        let drives = drives(root, state.path())?;
        let series = drives.latest(None)?.series;
        let titles: Vec<&str> = series.iter().map(|it| it.title.as_str()).collect();
        assert_eq!(titles, ["Alone", "Blake", "Scans"]);

        let blake = drives.details(&series[1].key.id)?;
        let numbers: Vec<&str> = blake
            .books
            .iter()
            .map(|it| it.name.number.as_str())
            .collect();
        assert_eq!(numbers, ["1", "2", "10"]);
        assert_eq!(blake.books[0].name.kind, Kind::Volume);

        let pages = drives.pages(&blake.books[0].key.id)?;
        let widths: Vec<_> = pages
            .sizes
            .iter()
            .map(|size| size.map(|it| it.width))
            .collect();
        assert_eq!(widths, [Some(20), Some(40), Some(20)]);
        assert_eq!(
            drives.page(&blake.books[0].key.id, 1, &|| true)?,
            picture(40, 30)?
        );
        assert!(drives.page(&blake.books[0].key.id, 3, &|| true).is_err());
        assert_eq!(drives.search("bla")?.len(), 1);
        Ok(())
    }

    #[test]
    fn a_series_is_found_by_what_its_name_tells() -> TestResult {
        let (drive, state) = (tempfile::tempdir()?, tempfile::tempdir()?);
        for directory in [
            "Lantern, The by Ada Morel (Orchard, 2019)",
            "Lantern, The by Bo Lin (Orchard, 2004)",
            "Meridian",
        ] {
            let path = drive.path().join(directory).join("Lantern, The v02.cbz");
            write_book(&path, &[("1.png", 20)])?;
        }
        let drives = drives(drive.path(), state.path())?;
        let all = drives.all(None, 0)?.series;
        let told: Vec<_> = all.iter().map(|it| (&*it.title, it.year)).collect();
        assert_eq!(
            told,
            [
                ("The Lantern", Some(2004)),
                ("The Lantern", Some(2019)),
                ("Meridian", None)
            ]
        );
        assert_eq!(drives.search("lantern 2004")?.len(), 1);
        let found = drives.search("lantern ada")?;
        assert_eq!(found.len(), 1);
        let details = drives.details(&found[0].key.id)?;
        assert_eq!(details.authors, ["Ada Morel"]);
        assert_eq!(details.books[0].name, Name::volume("2"));
        Ok(())
    }

    fn write_novel(path: &Path, title: &str, author: &str, more: &str) -> TestResult {
        fs::create_dir_all(path.parent().ok_or("no directory")?)?;
        let package = format!(
            r#"<package xmlns:dc="dc"><metadata><dc:title>{title}</dc:title>{more}
            <dc:creator>{author}</dc:creator></metadata>
            <manifest><item id="a" href="a.xhtml"/></manifest>
            <spine><itemref idref="a"/></spine></package>"#
        );
        let container = r#"<container><rootfile full-path="p.opf"/></container>"#;
        let mut book = zip::ZipWriter::new(fs::File::create(path)?);
        for (name, text) in [
            ("META-INF/container.xml", container),
            ("p.opf", &package),
            ("a.xhtml", "<p>Tyger</p>"),
        ] {
            book.start_file(name, zip::write::SimpleFileOptions::default())?;
            book.write_all(text.as_bytes())?;
        }
        book.finish()?;
        Ok(())
    }

    #[test]
    fn the_books_make_series_by_what_they_tell() -> TestResult {
        let (drive, state) = (tempfile::tempdir()?, tempfile::tempdir()?);
        let root = drive.path();
        let of = |number| {
            format!(
                r#"<meta name="calibre:series" content="Boats"/>
                <meta name="calibre:series_index" content="{number}"/>"#
            )
        };
        write_novel(&root.join("Romans/x1.epub"), "Nine", "Morel, Ada", "")?;
        write_novel(&root.join("Romans/Bo Lin/x2.epub"), "Sails", "", &of(10))?;
        write_novel(&root.join("Romans/Bo Lin/x3.epub"), "Boats 2", "", &of(2))?;
        write_novel(&root.join("Bo Lin/x4.epub"), "Anchor", "Bo Lin", "")?;
        write_novel(
            &root.join("Romans/Boats/x5.epub"),
            "Boats Adrift",
            "Bo Lin",
            &of(11),
        )?;
        write_novel(
            &root.join("Romans/Boats/x6.epub"),
            "Boats",
            "Bo Lin",
            &of(1),
        )?;
        let by = "<ComicInfo><Writer>Ada Morel</Writer></ComicInfo>";
        for name in ["Aube", "Brume"] {
            write_told(&root.join(format!("BD/{name}.cbz")), by)?;
        }
        for path in [
            "Mangas/Eri Kato/Meridian/Meridian T1.cbz",
            "Mangas/Eri Kato/Meridian/Meridian T2.cbz",
            "Mangas/Citadel/Citadel T1.cbz",
            "Blake/Blake T1.cbz",
        ] {
            write_book(&root.join(path), &[("1.png", 20)])?;
        }
        let open = || -> io::Result<Drives> {
            let drives = Drives::new(0, Notes::open(state.path().join("places.json"))?);
            let insides = Notes::open(state.path().join("insides.json"))?;
            let drives = drives.reading_inside(insides);
            drives.show(&[root.to_owned()]);
            Ok(drives)
        };
        let drives = open()?;
        assert!(drives.read_inside() && !drives.read_inside());
        let told = |drives: &Drives| -> Result<Vec<String>> {
            let all = drives.all(None, 0)?.series.into_iter();
            let told = all.map(|it| {
                let by = it.authors.join(", ");
                let (kind, books) = (it.kind, it.books.unwrap_or_default());
                format!("{} / {by} / {kind:?} / {books}", it.title)
            });
            Ok(told.collect())
        };
        let expected = [
            "Anchor / Bo Lin / Some(Novel) / 1",
            "Aube / Ada Morel / Some(Comic) / 1",
            "Blake /  / Some(Comic) / 1",
            "Boats / Bo Lin / Some(Novel) / 4",
            "Brume / Ada Morel / Some(Comic) / 1",
            "Citadel /  / Some(Manga) / 1",
            "Meridian / Eri Kato / Some(Manga) / 2",
            "Nine / Ada Morel / Some(Novel) / 1",
        ];
        assert_eq!(told(&drives)?, expected);
        let boats = drives.search("boats")?.remove(0);
        let books = drives.details(&boats.key.id)?.books;
        let names: Vec<_> = books
            .iter()
            .map(|it| (&*it.name.number, &*it.name.title))
            .collect();
        assert_eq!(
            names,
            [("1", ""), ("2", ""), ("10", "Sails"), ("11", "Adrift")]
        );
        // It is kept, and what changes is read again.
        let drives = open()?;
        assert_eq!(told(&drives)?, expected);
        write_novel(&root.join("Romans/x1.epub"), "Nine lives", "Morel, Ada", "")?;
        assert!(drives.read_inside());
        assert_eq!(
            told(&drives)?[7],
            "Nine lives / Ada Morel / Some(Novel) / 1"
        );
        Ok(())
    }

    #[test]
    fn series_and_books_keep_their_ids() -> TestResult {
        let (first, second, state) = (
            tempfile::tempdir()?,
            tempfile::tempdir()?,
            tempfile::tempdir()?,
        );
        let of = r#"<meta name="calibre:series" content="Boats"/>"#;
        write_novel(&first.path().join("x.epub"), "Sails", "Bo Lin", of)?;
        write_novel(&first.path().join("Kite.epub"), "Kite", "Ada Morel", "")?;
        for (drive, number) in [(&first, 1), (&second, 1), (&second, 2)] {
            let path = drive
                .path()
                .join(format!("Mangas/Blake/Blake T{number}.cbz"));
            write_book(&path, &[("1.png", 20)])?;
        }
        let drives = Drives::new(0, Notes::open(state.path().join("places.json"))?);
        let drives = drives.reading_inside(Notes::open(state.path().join("insides.json"))?);
        drives.show(&[first.path().to_owned(), second.path().to_owned()]);
        drives.read_inside();
        let url = |path: &str| Uuid::new_v5(&Uuid::NAMESPACE_URL, path.as_bytes()).to_string();
        let boats = Uuid::new_v5(&Uuid::NAMESPACE_OID, b"bo lin\nboats").to_string();
        let all = drives.all(None, 0)?.series;
        let ids: Vec<&str> = all.iter().map(|it| &*it.key.id).collect();
        let kite = format!("s-{}", url("Kite.epub"));
        assert_eq!(ids, [&url("Mangas/Blake"), &boats, &kite]);
        let books = drives.details(ids[0])?.books;
        let books: Vec<&str> = books.iter().map(|it| &*it.key.id).collect();
        let blake = [1, 2].map(|number| url(&format!("Mangas/Blake/Blake T{number}.cbz")));
        assert_eq!(books, blake);
        Ok(())
    }

    #[test]
    fn comics_that_tell_their_numbers_are_in_order() -> TestResult {
        let (drive, state) = (tempfile::tempdir()?, tempfile::tempdir()?);
        for (name, number) in [("The Tower", 1), ("The Fall", 2), ("The Rise", 3)] {
            let about = format!("<ComicInfo><Number>{number}</Number></ComicInfo>");
            write_told(&drive.path().join(format!("Lantern/{name}.cbz")), &about)?;
        }
        let kept = state.path().join("insides.json");
        let open = || -> io::Result<Drives> {
            let drives = Drives::new(0, Notes::open(state.path().join("places.json"))?);
            let drives = drives.reading_inside(Notes::open(kept.clone())?);
            drives.show(&[drive.path().to_owned()]);
            Ok(drives)
        };
        let titles = |drives: &Drives| -> Result<Vec<String>> {
            let series = drives.all(None, 0)?.series.remove(0);
            let books = drives.details(&series.key.id)?.books.into_iter();
            Ok(books.map(|it| it.name.title).collect())
        };
        let expected = ["The Tower", "The Fall", "The Rise"];
        let drives = open()?;
        assert!(drives.read_inside());
        assert_eq!(titles(&drives)?, expected);
        // An older version kept no number.
        let notes = fs::read_to_string(&kept)?;
        let older = notes.replace("\"format\":1", "\"format\":0");
        assert_ne!(older, notes);
        fs::write(&kept, older)?;
        let drives = open()?;
        assert!(drives.read_inside() && !drives.read_inside());
        assert_eq!(titles(&drives)?, expected);
        Ok(())
    }

    #[test]
    fn a_volume_between_two_others_is_read_between_them() -> TestResult {
        let (drive, state) = (tempfile::tempdir()?, tempfile::tempdir()?);
        for name in [
            "Blake T10",
            "Blake T10.5",
            "Blake T11",
            "Blake T2",
            "Blake Guide",
        ] {
            let file = drive.path().join(format!("Blake/{name}.cbz"));
            write_book(&file, &[("1.png", 20)])?;
        }
        let drives = drives(drive.path(), state.path())?;
        let series = drives.latest(None)?.series.remove(0);
        let books = drives.details(&series.key.id)?.books;
        let numbers: Vec<_> = books.iter().map(|book| &*book.name.number).collect();
        assert_eq!(numbers, ["", "2", "10", "10.5", "11"]);
        Ok(())
    }

    #[test]
    fn the_place_in_a_book_is_found_again() -> TestResult {
        let (drive, state) = (tempfile::tempdir()?, tempfile::tempdir()?);
        for number in [1, 2] {
            let file = drive.path().join(format!("Blake/Blake {number}.cbz"));
            write_book(&file, &[("1.png", 20), ("2.png", 20), ("3.png", 20)])?;
        }
        let first = drives(drive.path(), state.path())?;
        assert!(first.started()?.is_empty());
        let series = first.latest(None)?.series.remove(0);
        let books = first.details(&series.key.id)?.books;
        let progress = Progress {
            page: 1,
            finished: false,
            at: None,
            spot: None,
        };
        first.mark(&books[0].key.id, progress)?;

        let again = drives(drive.path(), state.path())?;
        let started = again.started()?;
        assert_eq!(started.len(), 1);
        assert_eq!((started[0].progress, started[0].pages), (progress, 3));

        let finished = Progress {
            page: 2,
            finished: true,
            at: None,
            spot: None,
        };
        again.mark(&books[0].key.id, finished)?;
        assert_eq!(again.started()?[0].key, books[1].key);
        assert_eq!(again.latest(None)?.series[0].unread, Some(1));
        again.mark(&books[0].key.id, Progress::default())?;
        assert!(again.started()?.is_empty());
        Ok(())
    }

    #[test]
    fn a_damaged_book_does_not_hide_the_others() -> TestResult {
        let (drive, state) = (tempfile::tempdir()?, tempfile::tempdir()?);
        write_book(&drive.path().join("Blake/2.cbz"), &[("1.png", 20)])?;
        fs::write(drive.path().join("Blake/1.cbz"), "cut")?;
        let drives = drives(drive.path(), state.path())?;
        let series = drives.latest(None)?.series.remove(0);
        let books = drives.details(&series.key.id)?.books;
        assert_eq!(books.len(), 2);
        assert!(matches!(
            drives.pages(&books[0].key.id),
            Err(Error::Damaged(_))
        ));
        assert_eq!(drives.pages(&books[1].key.id)?.sizes.len(), 1);
        Ok(())
    }
}
