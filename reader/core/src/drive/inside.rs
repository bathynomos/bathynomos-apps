//! What the books of the drives tell once they are opened, which is kept, and the
//! series that they make then.

use std::collections::BTreeMap;

use bathynomos_book_files::{
    About, Direction, Item, Key as SeriesKey, Kind as Content, Shelf, Source, arrange,
};
use uuid::Uuid;

use super::{FileBook, Folder, Folders, id_of, id_of_one};
use crate::archive;
use crate::shelf::{Flow, Kind};

/// That of the notes. Before 1, comics told neither their series nor their numbers.
pub(super) const FORMAT: u32 = 1;

/// What tells a book of a drive from another in its place, and what it says.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Inside {
    pub(super) version: String,
    /// The [`FORMAT`] of what follows; an older one kept less.
    #[serde(default)]
    pub(super) format: u32,
    pub(super) title: String,
    pub(super) authors: Vec<String>,
    pub(super) series: Option<String>,
    pub(super) number: Option<String>,
    pub(super) flow: Option<Flow>,
}

/// The books to open: all the volumes of a comic have the same authors, so that the
/// first is enough, with those whose files do not tell their numbers.
pub fn to_read(found: &Folders) -> Vec<FileBook> {
    let mut books = Vec::new();
    for folder in arranged(found, &BTreeMap::new()).into_values() {
        let mut has_first = false;
        books.extend(folder.books.into_iter().filter(|book| {
            archive::is_novel(&book.path)
                || !std::mem::replace(&mut has_first, true)
                || book.name.number.is_empty()
        }));
    }
    books
}

/// The series of the drives, from the directories and from what the books tell.
pub fn arranged(found: &Folders, told: &BTreeMap<String, Inside>) -> Folders {
    let books: Vec<&FileBook> = found.values().flat_map(|folder| &folder.books).collect();
    let abouts: Vec<About> = books
        .iter()
        .map(|book| about(book, told.get(&book.id)))
        .collect();
    let items = books.iter().zip(&abouts).map(|(book, about)| Item {
        path: &book.within,
        about,
        source: if told.contains_key(&book.id) {
            Source::Book
        } else {
            Source::Unread
        },
    });
    let mut folders = Folders::new();
    for series in arrange(items) {
        let named = series.books.into_iter().filter_map(|volume| {
            let book = *books.get(volume.index)?;
            Some(FileBook {
                name: volume.name,
                ..book.clone()
            })
        });
        let books: Vec<FileBook> = named.collect();
        let id = match series.key {
            SeriesKey::Directory(directory) => id_of(&directory),
            SeriesKey::Told(author, title) => {
                let name = format!("{author}\n{title}");
                Uuid::new_v5(&Uuid::NAMESPACE_OID, name.as_bytes()).to_string()
            }
            SeriesKey::Alone(_) => id_of_one(books.first().map_or("", |book| &book.id)),
        };
        let folder = Folder {
            heading: series.heading,
            books,
            kind: Some(match series.shelf {
                Shelf::Novels => Kind::Novel,
                Shelf::Manga => Kind::Manga,
                Shelf::Comics => Kind::Comic,
            }),
        };
        folders.insert(id, folder);
    }
    folders
}

fn about(book: &FileBook, inside: Option<&Inside>) -> About {
    let about = About::nothing(if archive::is_novel(&book.path) {
        Content::Text
    } else {
        Content::Pictures
    });
    let Some(inside) = inside.cloned() else {
        return about;
    };
    About {
        title: inside.title,
        series: inside.series.unwrap_or_default(),
        number: inside.number.unwrap_or_default(),
        authors: inside.authors,
        direction: inside.flow.map(|flow| match flow {
            Flow::RightToLeft => Direction::RightToLeft,
            Flow::LeftToRight | Flow::Down => Direction::LeftToRight,
        }),
        ..about
    }
}
