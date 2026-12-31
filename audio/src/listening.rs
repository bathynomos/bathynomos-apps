//! The book that is read to the listener: where they are in it, how fast it goes, and
//! when it stops by itself.

use std::sync::Arc;
use std::time::{Duration, Instant};

use bathynomos_audio_core::book::{Book, Bookmark, Chapter};
use bathynomos_audio_core::timer::{Heard, Step, Timer, Until};
use jiff::Timestamp;

pub struct Listening {
    /// That of the book in the records.
    id: String,
    book: Arc<Book>,
    speed: f64,
    timer: Option<Timer>,
    /// The file and the place in it that were heard last.
    heard: (usize, Duration),
    /// The sound went to the end of the last file.
    is_over: bool,
}

impl Listening {
    /// Starts from this file and this place in it.
    pub fn new(id: String, book: Arc<Book>, speed: f64, start: (usize, Duration)) -> Self {
        Self {
            id,
            book,
            speed,
            timer: None,
            heard: start,
            is_over: false,
        }
    }

    pub fn id(&self) -> &str {
        &self.id
    }

    pub fn book(&self) -> &Book {
        &self.book
    }

    pub fn speed(&self) -> f64 {
        self.speed
    }

    pub fn timer(&self) -> Option<&Timer> {
        self.timer.as_ref()
    }

    /// Before the timer stops the sound.
    pub fn wait(&self) -> Option<Duration> {
        let timer = self.timer.as_ref()?;
        Some(timer.left().unwrap_or_else(|| self.left_of_chapter()))
    }

    /// The file and the place in it that were heard last.
    pub fn heard(&self) -> (usize, Duration) {
        self.heard
    }

    /// The place of the chapter that is heard, among those of the book.
    pub fn chapter(&self) -> usize {
        let (file, at) = self.heard;
        self.book.chapter_at(file, at).unwrap_or(0)
    }

    pub fn current(&self) -> Option<&Chapter> {
        self.book.chapters().get(self.chapter())
    }

    /// At the speed that it is heard.
    fn left_of_chapter(&self) -> Duration {
        let (_, at) = self.heard;
        let left = self.current().map_or(Duration::ZERO, |chapter| {
            (chapter.start + chapter.length).saturating_sub(at)
        });
        left.div_f64(self.speed)
    }

    /// What is left of the book.
    pub fn left(&self) -> Duration {
        let (file, at) = self.heard;
        let before = self.book.place(file, at, Timestamp::UNIX_EPOCH);
        let before = before.and_then(|place| self.book.heard(&place));
        let length = self.book.length();
        length.saturating_sub(before.unwrap_or_default())
    }

    pub fn bookmark(&self, now: Timestamp) -> Option<Bookmark> {
        let (file, at) = self.heard;
        let mut place = self.book.place(file, at, now)?;
        place.is_finished |= self.is_over;
        Some(Bookmark {
            place,
            speed: self.speed,
        })
    }

    /// Its chapters were read in its files.
    pub fn learn(&mut self, book: Arc<Book>) {
        self.book = book;
    }

    pub fn hasten(&mut self, speed: f64) {
        self.speed = speed;
    }

    pub fn stop_at(&mut self, until: Option<Until>) {
        self.timer = until.map(Timer::new);
    }

    /// The listener goes there.
    pub fn go_to(&mut self, file: usize, at: Duration) {
        self.reach(file, at);
        if let Some(timer) = &mut self.timer {
            timer.go_elsewhere();
        }
    }

    /// The sound is at this place.
    pub fn reach(&mut self, file: usize, at: Duration) {
        self.heard = (file, at);
        self.is_over = false;
    }

    /// It is heard there now. What the timer says of it, if there is one.
    pub fn time(&mut self, now: Instant) -> Option<Step> {
        let heard = Heard {
            file: self.heard.0,
            chapter: self.chapter(),
            left: self.left_of_chapter(),
        };
        Some(self.timer.as_mut()?.hear(heard, now))
    }

    /// The last file ended by itself.
    pub fn finish(&mut self) {
        self.is_over = true;
    }

    pub fn rest(&mut self) {
        if let Some(timer) = &mut self.timer {
            timer.rest();
        }
    }
}
