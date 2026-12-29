//! What the books of the drives tell once they are opened, which is kept, and the
//! series that they make then: a novel is not one of a series because it is beside
//! another.

use std::collections::BTreeMap;

use uuid::Uuid;

use super::{FileBook, Folder, Folders, put};
use crate::archive;
use crate::naming::{self, Heading, Kind as NameKind, Name};
use crate::shelf::{Flow, Kind};

/// What tells a book of a drive from another in its place, and what it says.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Inside {
    pub(super) version: String,
    pub(super) title: String,
    pub(super) authors: Vec<String>,
    pub(super) series: Option<String>,
    pub(super) number: Option<String>,
    pub(super) flow: Option<Flow>,
}

/// The directories at the top of a drive whose name is that of a kind of books.
fn kind_of(directory: &str) -> Option<Kind> {
    match directory.to_lowercase().as_str() {
        "manga" | "mangas" => Some(Kind::Manga),
        "comic" | "comics" | "bd" => Some(Kind::Comic),
        "novel" | "novels" | "roman" | "romans" => Some(Kind::Novel),
        _ => None,
    }
}

/// The series of the drives, from the directories and from what the books tell.
pub fn arranged(found: &Folders, told: &BTreeMap<String, Inside>) -> Folders {
    let mut folders = Folders::new();
    for (id, folder) in found {
        let mut directories = folder.directories.iter();
        let kind = folder.directories.first().and_then(|it| kind_of(it));
        if kind.is_some() {
            directories.next();
        }
        // Under a kind there may be authors, and their series under them.
        let above = directories.next().filter(|_| kind.is_some());
        let is_loose = kind.is_some() && above.is_none();
        let author = above.filter(|_| directories.next().is_some());
        let mut rest = Folder {
            books: Vec::new(),
            kind,
            ..folder.clone()
        };
        for book in &folder.books {
            let inside = told.get(&book.id);
            let is_novel = archive::is_novel(&book.path);
            let is_alone = is_loose || is_novel && book.name.kind == NameKind::Other;
            let series = inside.filter(|_| is_novel).and_then(|it| {
                let title = it.series.as_ref()?;
                Some((it, title))
            });
            let (id, mut one) = match (series, inside) {
                (Some((inside, title)), _) => in_series(book, inside, title),
                (None, inside) if is_alone => alone(book, inside),
                _ => {
                    rest.books.push(book.clone());
                    continue;
                }
            };
            one.kind = kind.or_else(|| Some(kind_told(is_novel, inside)));
            credit(&mut one, inside, above);
            put(&mut folders, id, one);
        }
        let Some(first) = rest.books.first() else {
            continue;
        };
        let inside = told.get(&first.id);
        rest.kind = kind.or_else(|| {
            let is_novel = rest.books.iter().all(|it| archive::is_novel(&it.path));
            Some(kind_told(is_novel, inside))
        });
        credit(&mut rest, inside, author);
        put(&mut folders, id.clone(), rest);
    }
    for folder in folders.values_mut() {
        in_order(&mut folder.books);
    }
    folders
}

fn kind_told(is_novel: bool, inside: Option<&Inside>) -> Kind {
    match inside.and_then(|it| it.flow) {
        _ if is_novel => Kind::Novel,
        Some(Flow::RightToLeft) => Kind::Manga,
        _ => Kind::Comic,
    }
}

/// Volumes follow their numbers, whatever their files are called.
fn in_order(books: &mut [FileBook]) {
    let is_numbered = |book: &FileBook| book.name.kind == NameKind::Volume;
    if books.iter().all(is_numbered) {
        books.sort_by(|a, b| naming::order(&a.name.number, &b.name.number));
    }
}

/// Tells who made a series: what the book says is more exact than its name, and
/// that than the directory above.
fn credit(folder: &mut Folder, inside: Option<&Inside>, above: Option<&String>) {
    let authors = &mut folder.heading.authors;
    match inside {
        Some(inside) if !inside.authors.is_empty() => authors.clone_from(&inside.authors),
        _ if authors.is_empty() => authors.extend(above.cloned()),
        _ => {}
    }
}

/// A novel of a series that it names, wherever its file is.
fn in_series(book: &FileBook, inside: &Inside, title: &str) -> (String, Folder) {
    let author = inside.authors.first().map_or("", String::as_str);
    let id = format!("{author}\n{title}").to_lowercase();
    let id = Uuid::new_v5(&Uuid::NAMESPACE_OID, id.as_bytes());
    // "The Lantern, volume 2" tells no more than the number.
    let is_more = !inside.title.to_lowercase().contains(&title.to_lowercase());
    let name = match &inside.number {
        Some(number) => Name {
            title: if is_more {
                inside.title.clone()
            } else {
                String::new()
            },
            ..Name::volume(number)
        },
        None if inside.title.is_empty() => book.name.clone(),
        None => Name::titled(&inside.title),
    };
    let heading = Heading {
        title: title.to_owned(),
        ..Heading::default()
    };
    (id.to_string(), of_one(book, name, heading))
}

/// A book that has nothing in common with those beside it.
fn alone(book: &FileBook, inside: Option<&Inside>) -> (String, Folder) {
    let mut heading = Heading::read(&super::title_of(&book.path));
    if let Some(inside) = inside.filter(|it| !it.title.is_empty()) {
        heading.title.clone_from(&inside.title);
    }
    let name = Name::titled(&heading.title);
    (super::id_of_one(&book.id), of_one(book, name, heading))
}

fn of_one(book: &FileBook, name: Name, heading: Heading) -> Folder {
    Folder {
        heading,
        books: vec![FileBook {
            name,
            ..book.clone()
        }],
        directories: Vec::new(),
        kind: None,
    }
}
