//! What stops the sound for a listener who falls asleep.

use std::time::{Duration, Instant};

/// The sound fades for this long before it stops, so that silence wakes nobody.
pub const FADE: Duration = Duration::from_secs(10);
/// A chapter that was this near its end has ended when the next one is heard. One leaves
/// it from further.
const NEAR: Duration = Duration::from_secs(3);

/// What the listener chooses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Until {
    /// Counted only while there is a sound.
    After(Duration),
    /// The end of the chapter, whichever is heard then.
    Chapter,
}

/// Those that they are offered.
pub const CHOICES: [Until; 5] = [
    Until::After(Duration::from_secs(15 * 60)),
    Until::After(Duration::from_secs(30 * 60)),
    Until::After(Duration::from_secs(45 * 60)),
    Until::After(Duration::from_secs(60 * 60)),
    Until::Chapter,
];

/// Where the listener is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Heard {
    /// The place of the file among those of the book.
    pub file: usize,
    pub chapter: usize,
    /// Before the end of the chapter, at the speed that it is heard.
    pub left: Duration,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Step {
    /// The sound goes on, this loud, from zero to one.
    GoesOn(f64),
    /// It stops now.
    Stops,
}

#[derive(Debug, Clone)]
pub struct Timer {
    until: Until,
    spent: Duration,
    /// When a sound was last heard, unless it stands still.
    last: Option<Instant>,
    heard: Option<Heard>,
}

impl Timer {
    pub fn new(until: Until) -> Self {
        Self {
            until,
            spent: Duration::ZERO,
            last: None,
            heard: None,
        }
    }

    pub fn until(&self) -> Until {
        self.until
    }

    /// Before the sound stops. `None` at the end of a chapter: only the book knows it.
    pub fn left(&self) -> Option<Duration> {
        match self.until {
            Until::After(wait) => Some(wait.saturating_sub(self.spent)),
            Until::Chapter => None,
        }
    }

    /// A sound is heard now.
    pub fn hear(&mut self, heard: Heard, now: Instant) -> Step {
        if let Some(last) = self.last.replace(now) {
            self.spent += now.saturating_duration_since(last);
        }
        let before = self.heard.replace(heard);
        match self.until {
            Until::After(wait) if self.spent >= wait => Step::Stops,
            Until::After(wait) => {
                let left = wait - self.spent;
                Step::GoesOn(left.div_duration_f64(FADE).min(1.0))
            }
            Until::Chapter => {
                let has_ended = before.is_some_and(|before| {
                    // The end of a file is that of a chapter, however long it was told
                    // to be.
                    let is_near = before.left < NEAR && heard.chapter == before.chapter + 1;
                    is_near || heard.file > before.file
                });
                if has_ended {
                    Step::Stops
                } else {
                    Step::GoesOn(1.0)
                }
            }
        }
    }

    /// The listener goes elsewhere by themselves: no chapter ends there.
    pub fn go_elsewhere(&mut self) {
        self.heard = None;
    }

    /// The sound stands still.
    pub fn rest(&mut self) {
        self.last = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn seconds(count: u64) -> Duration {
        Duration::from_secs(count)
    }

    fn heard(chapter: usize, left: u64) -> Heard {
        Heard {
            file: 0,
            chapter,
            left: seconds(left),
        }
    }

    #[test]
    fn the_sound_fades_then_stops() {
        let mut timer = Timer::new(Until::After(seconds(60)));
        let start = Instant::now();
        let mut step = |at| timer.hear(heard(0, 500), start + seconds(at));
        assert_eq!(step(0), Step::GoesOn(1.0));
        assert_eq!(step(50), Step::GoesOn(1.0));
        assert_eq!(step(55), Step::GoesOn(0.5));
        assert_eq!(step(60), Step::Stops);
    }

    #[test]
    fn a_pause_does_not_count() {
        let mut timer = Timer::new(Until::After(seconds(60)));
        let start = Instant::now();
        timer.hear(heard(0, 500), start);
        timer.hear(heard(0, 490), start + seconds(10));
        timer.rest();
        timer.hear(heard(0, 490), start + seconds(300));
        assert_eq!(timer.left(), Some(seconds(50)));
    }

    #[test]
    fn a_chapter_ends_by_itself_and_not_when_the_listener_leaves_it() {
        let mut timer = Timer::new(Until::Chapter);
        let now = Instant::now();
        timer.hear(heard(0, 300), now);
        assert_eq!(timer.hear(heard(1, 400), now), Step::GoesOn(1.0));
        assert_eq!(timer.hear(heard(1, 1), now), Step::GoesOn(1.0));
        timer.go_elsewhere();
        assert_eq!(timer.hear(heard(2, 1), now), Step::GoesOn(1.0));
        assert_eq!(timer.hear(heard(3, 400), now), Step::Stops);
    }

    #[test]
    fn a_chapter_ends_with_its_file_even_before_the_length_that_was_told() {
        let mut timer = Timer::new(Until::Chapter);
        let now = Instant::now();
        timer.hear(heard(0, 60), now);
        let next = Heard {
            file: 1,
            ..heard(1, 400)
        };
        assert_eq!(timer.hear(next, now), Step::Stops);
    }
}
