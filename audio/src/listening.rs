//! The book that is read to the listener: where they are in it, how fast it goes, and
//! when it stops by itself.

use std::sync::Arc;
use std::time::{Duration, Instant};

use bathynomos_audio_core::book::{Book, Bookmark, Chapter};
use bathynomos_audio_core::timer::{Heard, Step, Timer, Until};
use jiff::Timestamp;

/// How long after a book went on it may still go to where the listener stopped on another
/// device. A server that answers later does not take them away from what they hear.
const HASTE: Duration = Duration::from_secs(30);

/// A book that has just gone on from where the listener was.
struct Resumed {
    /// When they were there.
    since: Option<Timestamp>,
    at: Timestamp,
    clock: Instant,
}

pub struct Listening {
    /// That of the book in the records.
    id: String,
    book: Arc<Book>,
    speed: f64,
    timer: Option<Timer>,
    /// The file and the place in it that were heard last.
    heard: (usize, Duration),
    /// When they were; `None` as long as nothing was.
    heard_at: Option<Timestamp>,
    resumed: Option<Resumed>,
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
            heard_at: None,
            resumed: None,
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

    /// `None` as long as nothing was heard.
    pub fn bookmark(&self) -> Option<Bookmark> {
        let (file, at) = self.heard;
        let mut place = self.book.place(file, at, self.heard_at?)?;
        place.is_finished |= self.is_over && self.book.ends_here();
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

    /// It goes on from where the listener was then.
    pub fn resume(&mut self, since: Option<Timestamp>) {
        self.resumed = Some(Resumed {
            since,
            at: Timestamp::now(),
            clock: Instant::now(),
        });
    }

    /// Whether it has just gone on from a place that was there before the one of this time.
    pub fn is_behind(&self, stopped: Timestamp) -> bool {
        self.resumed.as_ref().is_some_and(|it| {
            let is_later = it.since.is_none_or(|since| since < stopped);
            is_later && stopped < it.at && it.clock.elapsed() < HASTE
        })
    }

    /// The listener goes there.
    pub fn go_to(&mut self, file: usize, at: Duration) {
        self.resumed = None;
        self.reach(file, at);
        if let Some(timer) = &mut self.timer {
            timer.go_elsewhere();
        }
    }

    /// The sound is at this place.
    pub fn reach(&mut self, file: usize, at: Duration) {
        self.heard = (file, at);
        self.heard_at = Some(Timestamp::now());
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
        self.heard_at = Some(Timestamp::now());
    }

    pub fn rest(&mut self) {
        if let Some(timer) = &mut self.timer {
            timer.rest();
        }
    }
}
