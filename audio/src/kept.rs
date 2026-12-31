//! The page of what was downloaded: the songs of an album are one line, which opens on
//! them.

use bathynomos_audio_core::downloads::{Download, Progress};
use bathynomos_audio_core::library::Song;
use bathynomos_kit::shelf::{Chosen, Entry, Line, Shelf};

use crate::options::Deed;

#[derive(Debug, Default)]
pub struct Kept {
    shelf: Shelf,
    /// Those of the shelf, in its order.
    songs: Vec<Download>,
}

/// What is asked for.
#[derive(Debug, Clone, PartialEq)]
pub enum Wish {
    /// To play the songs of this list from the one at this place among them.
    Play(Vec<String>, usize),
    /// To give up the download, or to remove it.
    Discard(Deed, Box<Song>),
}

/// What tells the album of a song from another with the same title; none for a song
/// outside any album.
fn album_of(song: &Song) -> Option<String> {
    let title = song.album.as_ref()?;
    let maker = song.album_artist.as_deref().unwrap_or_default();
    Some(format!("{}\n{maker}\n{title}", song.shelf))
}

impl Kept {
    /// Takes the downloads as they now are, the last asked for at the end.
    pub fn show(&mut self, songs: Vec<Download>) {
        let entries = songs.iter().map(|it| Entry {
            id: it.song.id.clone(),
            set: album_of(&it.song),
            order: (
                it.song.disc.unwrap_or_default(),
                it.song.track.unwrap_or_default(),
            ),
        });
        self.shelf.show(entries.collect());
        self.songs = songs;
    }

    pub fn shelf(&self) -> &Shelf {
        &self.shelf
    }

    pub fn shelf_mut(&mut self) -> &mut Shelf {
        &mut self.shelf
    }

    pub fn songs(&self) -> &[Download] {
        &self.songs
    }

    /// The album whose songs are listed.
    pub fn open_album(&self) -> Option<&str> {
        let set = self.shelf.open_set()?;
        let mut songs = self.songs.iter().map(|it| &it.song);
        let one = songs.find(|song| album_of(song).as_deref() == Some(set))?;
        one.album.as_deref()
    }

    /// The songs of a line.
    pub fn of(&self, line: &Line) -> Vec<&Download> {
        match line {
            Line::One(place) => vec![&self.songs[*place]],
            Line::Set(places) => places.iter().map(|&it| &self.songs[it]).collect(),
        }
    }

    /// Does what the line that has the focus is for.
    pub fn confirm(&mut self) -> Option<Wish> {
        match self.shelf.confirm()? {
            Chosen::Discard(place) => {
                let Download { song, progress, .. } = &self.songs[place];
                let deed = if *progress == Progress::Done {
                    Deed::Remove
                } else {
                    Deed::Cancel
                };
                Some(Wish::Discard(deed, Box::new(song.clone())))
            }
            Chosen::Open(place) => {
                let chosen = &self.songs[place].song.id;
                let lines = self.shelf.lines();
                let beside = lines.iter().filter(|it| matches!(it, Line::One(_)));
                let beside = beside.flat_map(|line| self.of(line));
                let whole = beside.filter(|it| it.progress == Progress::Done);
                let whole: Vec<String> = whole.map(|it| it.song.id.clone()).collect();
                let start = whole.iter().position(|it| it == chosen)?;
                Some(Wish::Play(whole, start))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use bathynomos_controller::buttons::Button;

    use super::*;

    fn download(id: &str, album: Option<&str>, track: u32, progress: Progress) -> Download {
        Download {
            song: Song {
                id: id.to_owned(),
                album: album.map(ToOwned::to_owned),
                track: Some(track),
                ..Song::default()
            },
            progress,
            is_paused: false,
            size: None,
        }
    }

    #[test]
    fn an_album_opens_on_its_songs_which_play_after_each_other() {
        let mut kept = Kept::default();
        kept.show(vec![
            download("two", Some("Tides"), 2, Progress::Done),
            download("one", Some("Tides"), 1, Progress::Waiting),
            download("three", Some("Tides"), 3, Progress::Done),
            download("alone", None, 0, Progress::Done),
        ]);
        assert_eq!(kept.shelf().lines().len(), 2);
        let alone = Wish::Play(vec!["alone".to_owned()], 0);
        assert_eq!(kept.confirm(), Some(alone));
        kept.shelf_mut().press(Button::Down);
        assert_eq!(kept.confirm(), None);
        assert_eq!(kept.open_album(), Some("Tides"));
        // It is not whole.
        assert_eq!(kept.confirm(), None);
        kept.shelf_mut().press(Button::Down);
        kept.shelf_mut().press(Button::Down);
        let whole = vec!["two".to_owned(), "three".to_owned()];
        assert_eq!(kept.confirm(), Some(Wish::Play(whole, 1)));
        kept.shelf_mut().press(Button::Right);
        let discarded = kept.songs()[2].song.clone();
        let wish = Wish::Discard(Deed::Remove, Box::new(discarded));
        assert_eq!(kept.confirm(), Some(wish));
    }
}
