//! How the view is told what can be done with what has the focus.

use bathynomos_kit_ui::described::{Describe, Described};
use cxx_qt::CxxQtType;

use super::audio::cover_of;
use super::audio::ffi::Audio;
use crate::options::{Choice, Deed, Subject};

impl Audio {
    /// What it is `about` (`artist`, `album`, `genre`, `playlist`, `song` or `episode`), its `title`, unless
    /// it has none, the `artist` of a song, or the podcast of an episode, a `cover`, and how many songs it has
    /// (`count`); the `choices` (`next`, `queue`, `list`, `unlist`,
    /// `download`, `cancel`, `remove`, `mark`, `unmark`, `album`, `artist` or `podcast`), and the one that has the `focus`. Empty while they are not open.
    pub fn options(&self) -> Described {
        let browsing = &self.rust().stage.browsing;
        let Some(options) = browsing.options() else {
            return Described::default();
        };
        let about = match options.about {
            Subject::Artist => "artist",
            Subject::Album => "album",
            Subject::Genre => "genre",
            Subject::Playlist => "playlist",
            Subject::Song => "song",
            Subject::Episode => "episode",
        };
        let first = options.tracks.first();
        let song = first.filter(|_| options.about == Subject::Song);
        let artist = song.and_then(|track| track.song().artist.as_deref());
        let podcast = first.filter(|_| options.about == Subject::Episode);
        let podcast = podcast.and_then(|track| track.song().album.as_deref());
        let cover = first.and_then(|track| browsing.records().face_of_song(track.song()));
        let cover = cover.map(cover_of);
        let choices: Vec<_> = options.choices.all().iter().map(name).collect();
        Described::default()
            .text("about", about)
            .text_if("title", options.title.as_deref())
            .text_if("artist", artist.or(podcast))
            .text_if("cover", cover.as_deref())
            .number("count", options.tracks.len())
            .texts("choices", &choices)
            .number("focus", options.choices.focus())
    }
}

fn name(choice: &Choice) -> String {
    let name = match choice {
        Choice::Next => "next",
        Choice::Queue => "queue",
        Choice::List(true) => "list",
        Choice::List(false) => "unlist",
        Choice::Download(Deed::Start) => "download",
        Choice::Download(Deed::Cancel) => "cancel",
        Choice::Download(Deed::Remove) => "remove",
        Choice::Album => "album",
        Choice::Artist => "artist",
        Choice::Mark(true) => "mark",
        Choice::Mark(false) => "unmark",
        Choice::Podcast => "podcast",
    };
    name.to_owned()
}
