//! What was counted of the novels, so that it is not counted again.

use std::path::PathBuf;
use std::sync::{Mutex, PoisonError};

use bathynomos_kit::files;
use bathynomos_kit::pictures::{self, Fate};
use serde::{Deserialize, Serialize};
use tracing::warn;
use uuid::Uuid;

use super::{Layout, Measure, Part};

/// What lays the text out: the number at the end goes up when it gives other pages, or a
/// text other places, between two versions.
const METHOD: &str = concat!(env!("CARGO_PKG_VERSION"), " 1");
/// Those of a few hundred novels. The ones that were counted long ago go first.
const MOST: u64 = 8 << 20;

/// What is known of a file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(super) struct Counted {
    method: String,
    /// That of the file, in bytes: one that has another is another.
    size: u64,
    layout: Layout,
    /// The characters that the pages of each part start with, in this layout.
    starts: Vec<Option<Vec<usize>>>,
    /// These are the same in all of them.
    measures: Vec<Option<Measure>>,
}

impl Counted {
    pub fn new(size: u64, layout: Layout, parts: usize) -> Self {
        Self {
            method: METHOD.to_owned(),
            size,
            layout,
            starts: vec![None; parts],
            measures: vec![None; parts],
        }
    }

    fn set_in(&mut self, layout: Layout) {
        if self.layout != layout {
            self.layout = layout;
            self.starts.fill(None);
        }
    }

    pub fn part(&self, part: usize) -> Option<Part> {
        let starts = self.starts.get(part)?.clone().filter(|it| !it.is_empty());
        Some(Part {
            starts: starts?,
            measure: self.measure(part)?.clone(),
        })
    }

    pub fn measure(&self, part: usize) -> Option<&Measure> {
        self.measures.get(part)?.as_ref()
    }

    fn add(&mut self, other: Self) {
        for (starts, known) in self.starts.iter_mut().zip(other.starts) {
            *starts = starts.take().or(known);
        }
        for (measure, known) in self.measures.iter_mut().zip(other.measures) {
            *measure = measure.take().or(known);
        }
    }

    pub fn learn(&mut self, part: usize, told: &Part) {
        if let (Some(starts), Some(measure)) =
            (self.starts.get_mut(part), self.measures.get_mut(part))
        {
            *starts = Some(told.starts.clone());
            *measure = Some(told.measure.clone());
        }
    }
}

/// The directory where they are kept, each in a file of its own.
pub(super) struct Counts {
    directory: PathBuf,
    /// Held while one is kept.
    order: Mutex<()>,
}

impl Counts {
    pub fn new(directory: PathBuf) -> Self {
        Self {
            directory,
            order: Mutex::default(),
        }
    }

    /// The name of a book may be long, and hold the key of a server.
    fn file(&self, book: &str) -> PathBuf {
        let hash = Uuid::new_v5(&Uuid::NAMESPACE_URL, book.as_bytes());
        self.directory.join(format!("{}.json", hash.simple()))
    }

    /// What is known of the parts of a book, by its lasting name, in this layout.
    pub fn of(&self, book: &str, size: u64, layout: Layout, parts: usize) -> Counted {
        let known = files::read::<Counted>(&self.file(book)).unwrap_or_else(|error| {
            // They are counted again, and take its place.
            warn!(%error, "what was counted of a novel is lost");
            None
        });
        let known = known.filter(|it| {
            let count = (it.starts.len(), it.measures.len());
            (&*it.method, it.size) == (METHOD, size) && count == (parts, parts)
        });
        let mut counted = known.unwrap_or_else(|| Counted::new(size, layout, parts));
        counted.set_in(layout);
        counted
    }

    /// Adds this to what is known of a book, which another thread may have told since.
    pub fn keep(&self, book: &str, counted: &mut Counted) {
        let _order = self.order.lock().unwrap_or_else(PoisonError::into_inner);
        counted.add(self.of(book, counted.size, counted.layout, counted.starts.len()));
        let kept = files::keep(&self.file(book), counted)
            .and_then(|()| pictures::trim(MOST, &self.directory, |_| Fate::MayGo));
        if let Err(error) = kept {
            warn!(%error, "what was counted of a novel is not kept");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::novel::text::{Frame, Sheets, Text};

    fn layout(width: f64) -> Layout {
        let frame = Frame::default();
        Sheets::new(&Text::default(), (width, 1648.0), 1.0, false, &frame).layout()
    }

    #[test]
    fn what_was_counted_is_known_again_for_the_same_file() -> std::io::Result<()> {
        let place = tempfile::tempdir()?;
        let counts = Counts::new(place.path().join("counts"));
        // Longer than the name of a file.
        let book = &"songs".repeat(60);
        let part = Part {
            starts: vec![0, 700],
            measure: Measure {
                length: 1200,
                entries: vec![(3, 40)],
                pages: Vec::new(),
            },
        };
        // The numbers of a layout are not round.
        let usual = layout(1236.0 / 1.3);
        let mut counted = counts.of(book, 9, usual, 2);
        let mut beside = counted.clone();
        counted.learn(1, &part);
        counts.keep(book, &mut counted);
        let again = counts.of(book, 9, usual, 2);
        assert_eq!((again.part(0), again.part(1)), (None, Some(part.clone())));
        // Another thread that started before does not know it.
        beside.learn(0, &Part::default());
        counts.keep(book, &mut beside);
        assert_eq!(counts.of(book, 9, usual, 2).part(1), Some(part.clone()));
        // In another layout, only the pages are to be counted again.
        let other = counts.of(book, 9, layout(800.0), 2);
        assert_eq!(
            (other.part(1), other.measure(1)),
            (None, Some(&part.measure))
        );
        // Another file took its place.
        assert_eq!(counts.of(book, 8, usual, 2).measure(1), None);
        files::replace(&counts.file(book), b"{")?;
        assert_eq!(counts.of(book, 9, usual, 2).measure(1), None);
        Ok(())
    }
}
