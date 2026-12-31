//! How the view is told of the book that is read to the listener.

use bathynomos_audio_core::book::{Chapter, SPEEDS};
use bathynomos_audio_core::timer::{self, Until};
use bathynomos_kit_ui::described::{Describe, Described, number};
use cxx_qt::CxxQtType;

use super::music::ffi::Music;
use crate::listening::Listening;
use crate::playing::Choice;

/// What the timer can be set to, in minutes; zero for the end of the chapter.
fn minutes(until: Until) -> u64 {
    match until {
        Until::After(wait) => wait.as_secs() / 60,
        Until::Chapter => 0,
    }
}

/// Its `title`, or nothing when only its `number` tells it, and its `length` in seconds.
pub(super) fn described(chapter: &Chapter, index: usize) -> Described {
    Described::default()
        .text_if("title", chapter.title.as_deref())
        .number("number", index + 1)
        .with("length", &chapter.length.as_secs_f64())
}

impl Music {
    fn listening(&self) -> Option<&Listening> {
        self.rust().stage.playing.listening()
    }

    /// The `chapter` that is heard, from 1, how many there are (`chapters`), what is
    /// `left` of the book, in seconds, and the `speed`; what the timer is set to
    /// (`timer`), in minutes, or zero for the end of the chapter, and how long is left
    /// before it ends (`wait`), in seconds. Empty when what plays is not a book.
    pub fn reading(&self) -> Described {
        let Some(listening) = self.listening() else {
            return Described::default();
        };
        let mut told = Described::default()
            .number("chapter", listening.chapter() + 1)
            .number("chapters", listening.book().chapters().len())
            .with("left", &listening.left().as_secs_f64())
            .with("speed", &listening.speed());
        if let Some(timer) = listening.timer() {
            told.put("timer", &(minutes(timer.until()) as f64));
            if let Some(left) = timer.left() {
                told.put("wait", &left.as_secs_f64());
            }
        }
        told
    }

    /// What is chosen for the book: whether it is its `speed` or else its timer, how many
    /// values there are (`count`), the one that there is now (`chosen`), and the one that
    /// has the `focus`. Empty while nothing is chosen.
    pub fn choice(&self) -> Described {
        let playing = &self.rust().stage.playing;
        let Some((choice, focus)) = playing.choice() else {
            return Described::default();
        };
        let chosen = playing.chosen(choice);
        Described::default()
            .with("speed", &(choice == Choice::Speed))
            .number("count", choice.count())
            .with("chosen", &super::music::index_or_none(chosen))
            .number("focus", focus)
    }

    /// A speed that can be chosen.
    pub fn speed_at(&self, index: i32) -> f64 {
        let index = usize::try_from(index).unwrap_or_default();
        SPEEDS.get(index).copied().unwrap_or(1.0)
    }

    /// What the timer can be set to, as the `timer` of [`Self::reading`]; -1 for never.
    pub fn timer_at(&self, index: i32) -> i32 {
        let index = usize::try_from(index).unwrap_or_default();
        let until = timer::CHOICES.get(index);
        until.map_or(-1, |&until| i32::try_from(minutes(until)).unwrap_or(-1))
    }

    /// A chapter of the book that is read.
    pub fn chapter_at(&self, index: i32) -> Described {
        let find = || {
            let index = usize::try_from(index).ok()?;
            let chapter = self.listening()?.book().chapters().get(index)?;
            Some(described(chapter, index))
        };
        find().unwrap_or_default()
    }

    pub fn chapter_focus(&self) -> i32 {
        number(self.rust().stage.playing.chapter_focus())
    }
}
