//! The playlists of the listener, and the list that they put songs in.

use serde::{Deserialize, Serialize};

use crate::library::Song;
use crate::server::{Result, Server, unless_absent};

/// Songs that the listener put together, by their identifiers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Listing {
    /// As the server knows it; `None` with the title.
    pub id: Option<String>,
    /// `None` for those that they added to their list.
    pub title: Option<String>,
    pub songs: Vec<String>,
}

impl Listing {
    /// Those that have songs. It asks for one after the other, as long as
    /// `is_wanted`: a server can have many.
    pub fn all_of_server(server: &dyn Server, is_wanted: impl Fn() -> bool) -> Result<Vec<Self>> {
        let ids = |songs: Vec<Song>| songs.into_iter().map(|song| song.id).collect();
        let mut all = vec![Self {
            id: None,
            title: None,
            songs: ids(unless_absent(server.list())?),
        }];
        for playlist in unless_absent(server.playlists())? {
            if !is_wanted() {
                break;
            }
            all.push(Self {
                songs: ids(unless_absent(server.playlist(&playlist.id))?),
                id: Some(playlist.id),
                title: Some(playlist.title),
            });
        }
        all.retain(|listing| !listing.songs.is_empty());
        Ok(all)
    }

    /// Puts a song at the start of the list of the listener, or takes it out.
    pub fn put_in_list(playlists: &mut Vec<Self>, song: &str, is_in: bool) {
        let place = playlists.iter().position(|it| it.title.is_none());
        let mut songs = place.map_or_else(Vec::new, |place| playlists.remove(place).songs);
        put_in(&mut songs, song, is_in);
        if !songs.is_empty() {
            let list = Self {
                id: None,
                title: None,
                songs,
            };
            playlists.insert(0, list);
        }
    }
}

/// Puts a song at the start of a list, unless it is there, or takes it out.
pub fn put_in(list: &mut Vec<String>, song: &str, is_in: bool) {
    if !is_in {
        list.retain(|it| it != song);
    } else if !list.iter().any(|it| it == song) {
        list.insert(0, song.to_owned());
    }
}
