//! How many times the listener played each song, and when they last did.

use std::collections::BTreeMap;

use bathynomos_audio_core::library::Song;
use jiff::Timestamp;
use serde::{Deserialize, Serialize};

/// What was heard here, by the identifiers of the songs.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Plays(BTreeMap<String, Count>);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
struct Count {
    times: u32,
    last: Timestamp,
}

impl Plays {
    pub fn add(&mut self, song: &str, at: Timestamp) {
        let count = self.0.entry(song.to_owned());
        let count = count.or_insert(Count { times: 0, last: at });
        count.times += 1;
        count.last = count.last.max(at);
    }

    /// A server counts what is heard here too, and elsewhere.
    pub fn times(&self, song: &Song) -> u32 {
        let here = self.0.get(&song.id).map_or(0, |it| it.times);
        here.max(song.plays)
    }

    pub fn last(&self, song: &Song) -> Option<Timestamp> {
        let here = self.0.get(&song.id).map(|it| it.last);
        here.max(song.played)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_a_server_counted_too_is_not_counted_twice() {
        let at = |second| Timestamp::from_second(second).unwrap_or_default();
        let song = |plays, played| Song {
            id: "a".into(),
            plays,
            played,
            ..Song::default()
        };
        let mut plays = Plays::default();
        assert_eq!(plays.last(&song(0, None)), None);
        plays.add("a", at(20));
        plays.add("a", at(10));
        let told = |it: &Song| (plays.times(it), plays.last(it));
        assert_eq!(told(&song(0, None)), (2, Some(at(20))));
        assert_eq!(told(&song(2, Some(at(20)))), (2, Some(at(20))));
        assert_eq!(told(&song(5, Some(at(30)))), (5, Some(at(30))));
    }
}
