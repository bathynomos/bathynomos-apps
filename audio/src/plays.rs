//! How many times the listener played each song, and when they last did.

use std::collections::BTreeMap;

use bathynomos_audio_core::library::Song;
use bathynomos_audio_core::server::scoped::scope_of;
use jiff::Timestamp;
use serde::{Deserialize, Serialize};

use crate::records::Records;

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
        let count = self.count(song, at);
        count.times += 1;
        count.last = count.last.max(at);
    }

    /// Leaves nothing of the server of this owner.
    pub fn forget(&mut self, owner: &str) {
        self.0.retain(|song, _| scope_of(song) != Some(owner));
    }

    /// The same, each song under the name of the one that is played in its place.
    pub fn as_in(&self, records: &Records) -> Self {
        let mut all = Self::default();
        for (song, count) in &self.0 {
            let Some(track) = records.find_twin(song) else {
                continue;
            };
            let both = all.count(&track.song().id, count.last);
            both.times += count.times;
            both.last = both.last.max(count.last);
        }
        for (played, twin) in records.twins_heard() {
            let twin = twin.song();
            if let Some(last) = twin.played {
                let both = all.count(played, last);
                both.times = both.times.max(twin.plays);
                both.last = both.last.max(last);
            }
        }
        all
    }

    fn count(&mut self, song: &str, at: Timestamp) -> &mut Count {
        let count = self.0.entry(song.to_owned());
        count.or_insert(Count { times: 0, last: at })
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
