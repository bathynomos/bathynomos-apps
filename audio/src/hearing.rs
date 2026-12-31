//! How much of each song the listener hears, for a server that keeps count.

use std::time::Duration;

use bathynomos_audio_core::server::scoped::scope_of;
use bathynomos_kit::activity::{SessionDetails, Spent};
use jiff::Timestamp;

use crate::track::Track;

/// A song counts once half of it was heard, or this long, in seconds.
const LONG_ENOUGH: f64 = 240.0;
/// Longer than between two reports of the player, in seconds: the listener went
/// elsewhere in the song.
const LEAP: f64 = 2.0;

/// What the listener did with a song.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Heard {
    /// At this time.
    Started(Timestamp),
    /// They heard enough of it to count, since this time.
    Enough(Timestamp),
    /// They left it at this place, and nothing plays.
    Stopped(Duration),
}

struct Current {
    track: Track,
    since: Timestamp,
    /// In seconds, as the next.
    place: f64,
    heard: f64,
    is_counted: bool,
    /// What happened to it and is not written down yet.
    details: SessionDetails,
    /// What of it is not written down yet.
    spent: Spent,
}

/// What was heard of a song and not written down yet.
#[derive(Debug, Clone, PartialEq)]
pub struct Listened {
    pub track: Track,
    pub spent: Spent,
    /// What happened meanwhile.
    pub details: SessionDetails,
}

#[derive(Default)]
pub struct Hearing {
    current: Option<Current>,
    listened: Option<Listened>,
}

impl Hearing {
    /// This song starts, maybe again. A server learns that its song stopped from its
    /// next one, but not from one of elsewhere.
    pub fn start(&mut self, track: &Track, since: Timestamp) -> Vec<(Track, Heard)> {
        let current = self.current.as_ref();
        // The player can tell of a song that was left before it started.
        if current.is_some_and(|it| it.track == *track && it.heard == 0.0) {
            return Vec::new();
        }
        let is_skipped = current.is_some_and(|it| it.track != *track && !it.is_counted);
        let left = self.stop();
        if is_skipped && let Some(listened) = &mut self.listened {
            listened.details.skipped += 1;
        }
        self.current = Some(Current {
            track: track.clone(),
            since,
            place: 0.0,
            heard: 0.0,
            is_counted: false,
            details: SessionDetails {
                plays: 1,
                ..SessionDetails::default()
            },
            spent: Spent::default(),
        });
        let from = |track: &Track| scope_of(&track.song().id).map(ToOwned::to_owned);
        let left = left.filter(|(left, _)| from(left) != from(track));
        let started = track
            .server()
            .map(|_| (track.clone(), Heard::Started(since)));
        left.into_iter().chain(started).collect()
    }

    /// The song is at this place, in seconds, and goes this much faster than it was
    /// recorded.
    pub fn reach(&mut self, place: f64, speed: f64, now: Timestamp) -> Option<(Track, Heard)> {
        let Some(current) = &mut self.current else {
            return None;
        };
        let step = place - current.place;
        current.place = place;
        if (0.0..LEAP).contains(&step) {
            current.heard += step;
            current
                .spent
                .add(now, Duration::from_secs_f64(step / speed));
        }
        let length = current.track.song().length.as_secs_f64();
        let enough = if length > 0.0 {
            LONG_ENOUGH.min(length / 2.0)
        } else {
            LONG_ENOUGH
        };
        if current.is_counted || current.heard < enough {
            return None;
        }
        current.is_counted = true;
        current.details.finished += 1;
        Some((current.track.clone(), Heard::Enough(current.since)))
    }

    /// What was heard so far is not to be written down.
    pub fn forget_spent(&mut self) {
        self.listened = None;
        if let Some(current) = &mut self.current {
            current.spent = Spent::default();
            current.details = SessionDetails::default();
        }
    }

    /// The song stands still, and the application may be ended before it goes on.
    pub fn set_down(&mut self) {
        if let Some(current) = &mut self.current
            && current.spent != Spent::default()
        {
            self.listened = Some(Listened {
                track: current.track.clone(),
                spent: std::mem::take(&mut current.spent),
                details: std::mem::take(&mut current.details),
            });
        }
    }

    /// What is to be written down, once.
    pub fn take_listened(&mut self) -> Option<Listened> {
        self.listened.take()
    }

    /// Nothing plays any more.
    pub fn stop(&mut self) -> Option<(Track, Heard)> {
        let current = self.current.take()?;
        let place = Duration::try_from_secs_f64(current.place).unwrap_or_default();
        self.listened = Some(Listened {
            track: current.track.clone(),
            spent: current.spent,
            details: current.details,
        });
        Some((current.track, Heard::Stopped(place)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::noting::Noting;
    use crate::track::{Source, test::track};
    use bathynomos_audio_core::downloads::Copies;
    use bathynomos_audio_core::library::Song;
    use std::sync::Arc;

    const SINCE: Timestamp = Timestamp::UNIX_EPOCH;

    fn song(seconds: u64) -> Track {
        song_of("ada", seconds)
    }

    /// Of a server of this owner.
    fn song_of(owner: &str, seconds: u64) -> Track {
        let song = Song {
            id: format!("{owner}/song"),
            length: Duration::from_secs(seconds),
            ..Song::default()
        };
        let server = Arc::new(Noting::default());
        Track::new(song, Source::Server(server, Copies::default(), None))
    }

    /// What is told of a song that is heard from one second to another.
    fn hear(hearing: &mut Hearing, from: u32, to: u32) -> Vec<Heard> {
        let told = (from..=to).filter_map(|second| hearing.reach(f64::from(second), 1.0, SINCE));
        told.map(|(_, heard)| heard).collect()
    }

    #[test]
    fn a_song_counts_once_half_of_it_was_heard() {
        let mut hearing = Hearing::default();
        let song = song(100);
        let started = [(song.clone(), Heard::Started(SINCE))];
        assert_eq!(hearing.start(&song, SINCE), started);
        assert_eq!(hear(&mut hearing, 0, 49), []);
        // What the listener goes past is not heard.
        assert_eq!(hear(&mut hearing, 90, 90), []);
        let played = Heard::Enough(SINCE);
        assert_eq!(hear(&mut hearing, 20, 60), [played]);
        // Once more, as it is repeated.
        assert_eq!(hearing.start(&song, SINCE), started);
        assert_eq!(hear(&mut hearing, 0, 100), [played]);
    }

    #[test]
    fn four_minutes_of_a_long_song_are_enough() {
        let mut hearing = Hearing::default();
        hearing.start(&song(3600), SINCE);
        assert_eq!(hear(&mut hearing, 0, 239), []);
        assert_eq!(hear(&mut hearing, 240, 240).len(), 1);
    }

    #[test]
    fn a_song_is_told_once_to_start_and_to_stop() {
        let mut hearing = Hearing::default();
        let song = song(100);
        hearing.start(&song, SINCE);
        assert_eq!(hearing.start(&song, SINCE), []);
        hearing.reach(1.0, 1.0, SINCE);
        let stopped = Heard::Stopped(Duration::from_secs(1));
        assert_eq!(hearing.stop(), Some((song, stopped)));
        assert_eq!(hearing.stop(), None);
    }

    #[test]
    fn a_song_that_is_left_for_another_before_it_counts_is_skipped() {
        let mut hearing = Hearing::default();
        hearing.start(&song(100), SINCE);
        hear(&mut hearing, 0, 10);
        hearing.start(&song(200), SINCE);
        let left = hearing.take_listened();
        let left = left.map(|it| (it.details.plays, it.details.finished, it.details.skipped));
        assert_eq!(left, Some((1, 0, 1)));
    }

    #[test]
    fn what_was_heard_of_a_song_is_told_once_it_is_left() {
        let mut hearing = Hearing::default();
        let song = song(100);
        hearing.start(&song, SINCE);
        hear(&mut hearing, 0, 60);
        assert_eq!(hearing.take_listened(), None);
        hearing.stop();
        let listened = hearing.take_listened();
        let listened = listened.map(|it| (it.track, it.spent.seconds(), it.details.finished));
        assert_eq!(listened, Some((song, 60, 1)));
        assert_eq!(hearing.take_listened(), None);
    }

    #[test]
    fn a_server_learns_that_another_place_took_over() {
        let mut hearing = Hearing::default();
        let (of_ada, of_bo) = (song(100), song_of("bo", 100));
        let of_drive = track(Song::default());
        let started = |song: &Track| (song.clone(), Heard::Started(SINCE));
        let stopped = |song| (song, Heard::Stopped(Duration::from_secs(1)));
        assert_eq!(hearing.start(&of_ada, SINCE), [started(&of_ada)]);
        hearing.reach(1.0, 1.0, SINCE);
        let heard = hearing.start(&of_bo, SINCE);
        assert_eq!(heard, [stopped(of_ada), started(&of_bo)]);
        hearing.reach(1.0, 1.0, SINCE);
        assert_eq!(hearing.start(&of_drive, SINCE), [stopped(of_bo)]);
    }
}
