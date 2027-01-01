//! What can be done with what has the focus, beside opening it.

use bathynomos_audio_core::downloads::Progress;
use bathynomos_kit::choices::Choices;

use crate::track::Track;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Choice {
    /// Play it after the song that plays.
    Next,
    /// Play it after all the others.
    Queue,
    /// Put it in the list of the listener, or take it out.
    List(bool),
    Download(Deed),
    /// Tell that it was heard, or take that back.
    Mark(bool),
    Album,
    Artist,
    Podcast,
}

/// What is done to the downloads of some songs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Deed {
    Start,
    /// Gives up those that are not whole.
    Cancel,
    Remove,
}

impl Deed {
    /// The first one to offer when the songs are this far.
    pub fn after(progress: Option<Progress>) -> Self {
        match progress {
            None => Self::Start,
            Some(Progress::Done) => Self::Remove,
            Some(_) => Self::Cancel,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Subject {
    Artist,
    Album,
    Genre,
    Playlist,
    Song,
    Episode,
}

pub struct Options {
    pub about: Subject,
    /// None for the songs outside any album, and for the list of the listener.
    pub title: Option<String>,
    /// Those that it has, one at least.
    pub tracks: Vec<Track>,
    pub choices: Choices<Choice>,
}

impl Options {
    /// `others` come after those that all music has.
    pub fn new(
        about: Subject,
        title: Option<String>,
        tracks: Vec<Track>,
        others: impl IntoIterator<Item = Choice>,
    ) -> Self {
        // An episode goes on from its own place, and not among songs.
        let is_music = about != Subject::Episode;
        let choices = [Choice::Next, Choice::Queue].into_iter();
        let choices = choices.filter(|_| is_music).chain(others);
        Self {
            about,
            title,
            tracks,
            choices: Choices::new(choices),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_focus_stays_on_what_is_done_to_the_downloads() {
        let focus = |held, deeds: &[Deed]| {
            let deeds = deeds.iter().copied().map(Choice::Download);
            let mut options = Options::new(Subject::Album, None, Vec::new(), deeds);
            options.choices.hold(Some(Choice::Download(held)));
            options.choices.held()
        };
        let removal = Some(Choice::Download(Deed::Remove));
        let start = Some(Choice::Download(Deed::Start));
        assert_eq!(focus(Deed::Remove, &[Deed::Start, Deed::Remove]), removal);
        assert_eq!(focus(Deed::Cancel, &[Deed::Start, Deed::Remove]), start);
        assert_eq!(focus(Deed::Cancel, &[Deed::Remove]), removal);
        assert_eq!(focus(Deed::Start, &[]), Some(Choice::Next));
    }
}
