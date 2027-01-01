//! How the view is told what there is to play. The places of the albums and of the
//! artists are those of the records.

use bathynomos_audio_core::library::{Album, Kind};
use bathynomos_kit::bathynomos;
use std::borrow::Cow;
use std::pin::Pin;
use std::time::Duration;

use bathynomos_kit::shelf::Line;
use bathynomos_kit_ui::described::{Describe, Described, number};
use bathynomos_kit_ui::downloads::put_progress;
use cxx_qt::CxxQtType;

use super::audio::ffi::{self, Audio};
use super::audio::{cover_of, index_or_none};
use super::listening;
use super::looks::described_look;
use super::touch;
use crate::browsing::{
    About, Action, BookAction, Browsing, Leaf, Of, PodcastAction, Section, Setting, Spot, Tab, Tool,
};
use crate::records::Card;
use crate::track::Track;

fn page(section: i32) -> Section {
    match (ffi::Section { repr: section }) {
        ffi::Section::Podcasts => Section::Podcasts,
        _ => Section::Home,
    }
}

fn section(section: Section) -> ffi::Section {
    match section {
        Section::Home => ffi::Section::Home,
        Section::Books => ffi::Section::Books,
        Section::Podcasts => ffi::Section::Podcasts,
        Section::Music => ffi::Section::Music,
        Section::Downloads => ffi::Section::Downloads,
        Section::Search => ffi::Section::Search,
        Section::Settings => ffi::Section::Settings,
    }
}

pub(super) fn tab(tab: Tab) -> ffi::Tab {
    match tab {
        Tab::Albums => ffi::Tab::Albums,
        Tab::Artists => ffi::Tab::Artists,
        Tab::Songs => ffi::Tab::Songs,
        Tab::Genres => ffi::Tab::Genres,
        Tab::Playlists => ffi::Tab::Playlists,
    }
}

fn tool(tool: Option<Tool>) -> ffi::Tool {
    match tool {
        None => ffi::Tool::NoTool,
        Some(Tool::Sort) => ffi::Tool::Sort,
        Some(Tool::Filter) => ffi::Tool::Filter,
        Some(Tool::Shuffle) => ffi::Tool::Mix,
    }
}

fn setting(setting: Setting) -> ffi::Setting {
    match setting {
        Setting::Server(_) => ffi::Setting::Server,
        Setting::SignOut(_) => ffi::Setting::SignOut,
        Setting::AnotherServer => ffi::Setting::AnotherServer,
        Setting::Drives => ffi::Setting::Drives,
        Setting::MobileData => ffi::Setting::MobileData,
        Setting::History => ffi::Setting::History,
        Setting::EraseHistory => ffi::Setting::EraseHistory,
        Setting::Updates => ffi::Setting::Updates,
    }
}

/// Its `title`, unless its songs are outside any album, its `artist`, or whether it
/// has `several`, its `year` and its `cover`; how many songs it has (`count`), and its `length` in seconds;
/// whether it was `downloaded` from the server.
fn described(browsing: &Browsing, album: Option<&Album>) -> Described {
    let Some(album) = album else {
        return Described::default();
    };
    let cover = browsing.records().face_of(album).map(cover_of);
    let tracks = browsing.records().tracks_of(album);
    let year = album.year.map(|year| year.to_string());
    Described::default()
        .text_if("title", album.title.as_deref())
        .text_if("artist", album.artist.as_deref())
        .text_if("year", year.as_deref())
        .text_if("cover", cover.as_deref())
        .number("count", album.songs.len())
        .with("several", &album.has_several_artists)
        .with("downloaded", &browsing.are_downloaded(&tracks))
        .with("length", &album.length.as_secs_f64())
}

/// Its `title`, its `artist`, who wrote it, its `cover`, its `length` in seconds, whether
/// it is `finished`, and, if the listener is somewhere in it, how much of it they heard,
/// from 0 to 1 (`heard`), what is `left`, in seconds, and the number of the `chapter` they
/// are in.
fn described_book(browsing: &Browsing, album: Option<&Album>) -> Described {
    album.map_or_else(Described::default, |album| {
        described_reading(browsing, album).with("book", &true)
    })
}

fn described_reading(browsing: &Browsing, album: &Album) -> Described {
    let books = browsing.books();
    let cover = browsing.records().face_of(album).map(cover_of);
    let told = Described::default()
        .text_if("title", album.title.as_deref())
        .text_if("artist", album.artist.as_deref())
        .text_if("cover", cover.as_deref())
        .with("length", &album.length.as_secs_f64())
        .with("finished", &books.is_finished(album));
    let place = books.bookmark(album).map(|it| it.place);
    let (Some(book), Some(heard), Some(place)) = (books.of(album), books.heard(album), place)
    else {
        return told;
    };
    told.with("heard", &heard.div_duration_f64(book.length()))
        .with("left", &(book.length() - heard).as_secs_f64())
        .number("chapter", book.chapter_of(&place).unwrap_or_default() + 1)
}

/// What `described_reading` tells of an `episode`, whose `artist` is its podcast, when it
/// came out, in seconds since 1970 (`published`), and whether it was `downloaded`.
fn described_episode(browsing: &Browsing, album: Option<&Album>) -> Described {
    let Some(album) = album else {
        return Described::default();
    };
    let song = album.songs.first();
    let mut told = described_reading(browsing, album)
        .with("episode", &true)
        .text_if("artist", song.and_then(|it| it.album.as_deref()))
        .with("downloaded", &browsing.is_downloaded(&album.id));
    if let Some(published) = song.and_then(|it| it.published) {
        told.put("published", &(published.as_second() as f64));
    }
    told
}

impl Audio {
    fn browsing(&self) -> &Browsing {
        &self.rust().stage.browsing
    }

    fn album(&self, place: Option<usize>) -> Described {
        let albums = self.browsing().records().albums();
        described(self.browsing(), place.and_then(|place| albums.get(place)))
    }

    fn card(&self, card: Option<Card>) -> Described {
        let (browsing, records) = (self.browsing(), self.browsing().records());
        match card {
            Some(Card::Book(place)) => described_book(browsing, records.books().get(place)),
            Some(Card::Album(place)) => self.album(Some(place)),
            Some(Card::Artist(place)) => self.artist_at(number(place)),
            Some(Card::Episode(place)) => self.episode_at(number(place)),
            Some(Card::Podcast(place)) => self.podcast_at(number(place)),
            Some(Card::FindPodcast) => Described::default().with("adds", &true),
            None => Described::default(),
        }
    }

    /// A `podcast`: its `title`, its `artist`, who makes it, its `cover`, what it is
    /// `about`, how many episodes it has (`count`), and how many of them are new
    /// (`unheard`).
    pub fn podcast_at(&self, place: i32) -> Described {
        let browsing = self.browsing();
        let Ok(place) = usize::try_from(place) else {
            return Described::default();
        };
        let Some(podcast) = browsing.records().podcasts().get(place) else {
            return Described::default();
        };
        let show = &podcast.show;
        let cover = podcast.face.as_ref().map(cover_of);
        Described::default()
            .with("podcast", &true)
            .text("title", &show.title)
            .text_if("artist", show.author.as_deref())
            .text_if("cover", cover.as_deref())
            .text("about", &show.about)
            .number("count", podcast.episodes.len())
            .number("unheard", browsing.new_episodes(place).len())
    }

    pub fn episode_of(&self, podcast: i32, index: i32) -> Described {
        let find = || {
            let podcasts = self.browsing().records().podcasts();
            let podcast = podcasts.get(usize::try_from(podcast).ok()?)?;
            podcast.episodes.get(usize::try_from(index).ok()?).copied()
        };
        self.episode_at(index_or_none(find()))
    }

    /// What `described_episode` tells, and whether it is the one that plays (`playing`).
    pub fn episode_at(&self, place: i32) -> Described {
        let readings = self.browsing().records().readings();
        let place = usize::try_from(place).ok();
        let episode = place.and_then(|place| readings.get(place));
        let listening = self.rust().stage.playing.listening();
        let is_playing = listening.is_some_and(|it| episode.is_some_and(|ep| ep.id == it.id()));
        described_episode(self.browsing(), episode).with("playing", &is_playing)
    }

    /// Its `title`, its `artist`, who makes it, its `cover`, and whether it is being added
    /// (`waiting`).
    pub fn suggested_at(&self, place: i32) -> Described {
        let place = usize::try_from(place).unwrap_or_default();
        let Some(suggested) = self.browsing().suggested().get(place) else {
            return Described::default();
        };
        let suggestion = &suggested.suggestion;
        Described::default()
            .text("title", &suggestion.title)
            .text_if("artist", suggestion.author.as_deref())
            .text("cover", &cover_of(&suggested.face))
            .with("waiting", &self.browsing().is_adding(place))
    }

    pub fn book_at(&self, place: i32) -> Described {
        self.card(usize::try_from(place).ok().map(Card::Book))
    }

    /// Its `title`, or nothing when only its `number` tells it, its `length` in seconds,
    /// and whether the listener is in it (`current`).
    pub fn chapter_of(&self, book: i32, index: i32) -> Described {
        let browsing = self.browsing();
        let find = || {
            let album = browsing
                .records()
                .books()
                .get(usize::try_from(book).ok()?)?;
            let index = usize::try_from(index).ok()?;
            let book = browsing.books().of(album)?;
            Some((album, book, index, book.chapters().get(index)?))
        };
        let Some((album, book, index, chapter)) = find() else {
            return Described::default();
        };
        let place = browsing.books().bookmark(album).map(|it| it.place);
        let current = place
            .filter(|place| !place.is_finished)
            .and_then(|place| book.chapter_of(&place));
        listening::described(chapter, index).with("current", &(current == Some(index)))
    }

    /// The page of the menu (`section`) and how many there are beside the search
    /// and the settings (`pages`); whether the focus is in the menu (`inMenu`), and on
    /// which entry of it (`entry`, or -1); how many `books`, `albums`, `artists`, `songs`, `genres` and `playlists`
    /// there are, and the one of the grid that has the focus (`focus`); what the page of the
    /// music shows, a `Browse.Tab` (`tab`), how many of them as they are looked through
    /// (`shown`), how many times that changed (`looked`), how many `tools` it has, whether the focus is on its tabs (`onTabs`), or on which `Browse.Tool`
    /// (`tool`), and how it is looked through (`look`, as `described_look` tells); whether what has the focus has options
    /// (`hasOptions`); what stands over the page (`leaf`), how many do (`depth`), its
    /// `artist`, with the `card` that has the focus, `album` or `playlist`, and on the
    /// page of songs, the `spot` and the
    /// `song` that have the focus, whether the server has some of them
    /// (`downloadable`), how far they are, a `Browse.Progress` (`state`), and from 0 to 1
    /// (`progress`); among the settings, the `setting` that has it, and
    /// which `server` when it is one,
    /// whether the drives are one of them (`offersDrives`), and whether the application
    /// may read them (`mayReadDrives`).
    pub fn browse(&self) -> Described {
        let browsing = self.browsing();
        let stage = &self.rust().stage;
        let entry = browsing.entry().map_or(-1, |page| section(page).repr);
        let records = browsing.records();
        let server = match browsing.setting() {
            Setting::Server(place) | Setting::SignOut(place) => place,
            _ => 0,
        };
        let told = Described::default()
            .with("section", &section(browsing.section()).repr)
            .with("inMenu", &browsing.entry().is_some())
            .with("entry", &entry)
            .number("pages", browsing.pages().len().saturating_sub(1))
            .number("books", records.books().len())
            .number("albums", records.albums().len())
            .number("artists", records.artists().len())
            .number("songs", records.songs().len())
            .number("genres", records.genres().len())
            .number("playlists", records.playlists().len())
            .number("shown", browsing.shown(browsing.tab()).len())
            .number("looked", browsing.looked())
            .number("tools", browsing.tools().len())
            .with("tool", &tool(browsing.tool()).repr)
            .with(
                "look",
                &browsing
                    .look()
                    .map_or_else(Described::default, described_look),
            )
            .with("tab", &tab(browsing.tab()).repr)
            .with("onTabs", &browsing.is_on_tabs())
            .with("downloads", &!browsing.kept().shelf().is_empty())
            .number("focus", browsing.grid_focus())
            .number("depth", browsing.depth())
            .with("hasOptions", &browsing.has_options())
            .with("setting", &setting(browsing.setting()).repr)
            .number("server", server)
            .with("offersDrives", &stage.may_read_drives().is_some())
            .with("offersHistory", &bathynomos::allows_history())
            .with("keepsHistory", &stage.keeps_history())
            .with("offersMobileData", &stage.mobile_data().is_some())
            .with("usesMobileData", &stage.mobile_data().unwrap_or_default())
            .with("offersUpdates", &stage.offers_updates())
            .with("mayReadDrives", &(stage.may_read_drives() == Some(true)));
        match browsing.leaf() {
            None => told.with("leaf", &ffi::Leaf::Nothing.repr),
            Some(Leaf::Artist { artist, focus }) => told
                .with("leaf", &ffi::Leaf::Artist.repr)
                .number("artist", artist)
                .number("card", focus),
            Some(Leaf::Book { book, focus }) => {
                let album = records.books().get(book);
                let known = album.and_then(|album| browsing.books().of(album));
                let spot = match (focus.held(), focus.action()) {
                    (Some(_), _) => ffi::Spot::Song,
                    (None, BookAction::Listen) => ffi::Spot::Listen,
                    (None, BookAction::Restart) => ffi::Spot::Restart,
                    (None, BookAction::Download) => ffi::Spot::Download,
                    (None, BookAction::Mark) => ffi::Spot::Mark,
                };
                let mut told = told
                    .with("leaf", &ffi::Leaf::Book.repr)
                    .number("book", book)
                    .with("spot", &spot.repr)
                    .with("song", &index_or_none(focus.held()))
                    .number("place", focus.place())
                    .number("chapters", known.map_or(0, |book| book.chapters().len()))
                    .with("downloadable", &browsing.has_book_download(book));
                if let Some(progress) = browsing.progress_of_book(book) {
                    put_progress(&mut told, progress);
                }
                told
            }
            Some(Leaf::Podcast { podcast, focus }) => {
                let spot = match (focus.held(), focus.action()) {
                    (Some(_), _) => ffi::Spot::Song,
                    (None, PodcastAction::Listen) => ffi::Spot::Listen,
                    (None, PodcastAction::Download) => ffi::Spot::Download,
                    (None, PodcastAction::Leave) => ffi::Spot::Leave,
                };
                let next = browsing.next_episode(podcast);
                let mut told = told
                    .with("leaf", &ffi::Leaf::Podcast.repr)
                    .number("podcast", podcast)
                    .with("spot", &spot.repr)
                    .with("song", &index_or_none(focus.held()))
                    .number("place", focus.place())
                    .with("next", &index_or_none(next))
                    .with("downloadable", &browsing.has_new_download(podcast));
                if let Some(progress) = browsing.progress_of_new(podcast) {
                    put_progress(&mut told, progress);
                }
                told
            }
            Some(Leaf::Suggestions { focus }) => told
                .with("leaf", &ffi::Leaf::Suggestions.repr)
                .number("suggestions", browsing.suggested().len())
                .number("card", focus),
            Some(Leaf::Kept) => told
                .with("leaf", &ffi::Leaf::Kept.repr)
                .text("kept", browsing.kept().open_album().unwrap_or_default()),
            Some(Leaf::Songs { of, focus }) => {
                let (spot, song) = match Spot::from(focus) {
                    Spot::Action(Action::Listen) => (ffi::Spot::Listen, None),
                    Spot::Action(Action::Shuffle) => (ffi::Spot::Shuffle, None),
                    Spot::Action(Action::Download) => (ffi::Spot::Download, None),
                    Spot::Action(Action::More) => (ffi::Spot::More, None),
                    Spot::Song(song) => (ffi::Spot::Song, Some(song)),
                };
                let told = match of {
                    Of::Album(album) => told
                        .with("leaf", &ffi::Leaf::Album.repr)
                        .number("album", album),
                    Of::Genre(genre) => told
                        .with("leaf", &ffi::Leaf::Genre.repr)
                        .number("genre", genre),
                    Of::Playlist(playlist) => told
                        .with("leaf", &ffi::Leaf::Playlist.repr)
                        .number("playlist", playlist),
                    Of::Songs => told,
                };
                let mut told = told
                    .with("spot", &spot.repr)
                    .with("song", &index_or_none(song))
                    .number("place", focus.place())
                    .with("downloadable", &browsing.has_download(of));
                if let Some(progress) = browsing.progress_of(of) {
                    put_progress(&mut told, progress);
                }
                told
            }
        }
    }

    pub fn rows_of(&self, section: i32) -> Described {
        let (browsing, section) = (self.browsing(), page(section));
        let rows = browsing.rows_of(section);
        Described::default()
            .number("rows", rows.all().len())
            .number("row", rows.row())
            .with("featured", &self.card(browsing.featured(section)))
    }

    pub fn row_at(&self, section: i32, row: i32) -> Described {
        let rows = self.browsing().rows_of(page(section));
        let row = usize::try_from(row).ok();
        let Some(row) = row.and_then(|row| rows.all().get(row)) else {
            return Described::default();
        };
        let about = match row.about {
            About::Played => ffi::About::Played,
            About::Added => ffi::About::Added,
            About::Artists => ffi::About::AlbumArtists,
            About::Downloaded => ffi::About::Downloaded,
            About::New => ffi::About::NewEpisodes,
            About::Podcasts => ffi::About::Followed,
        };
        Described::default()
            .with("about", &about.repr)
            .number("count", row.cards.len())
    }

    pub fn column_of(&self, section: i32, row: i32) -> i32 {
        let rows = self.browsing().rows_of(page(section));
        let row = usize::try_from(row).ok();
        number(row.map_or(0, |row| rows.column(row)))
    }

    pub fn card_at(&self, section: i32, row: i32, column: i32) -> Described {
        let rows = self.browsing().rows_of(page(section));
        let place = || {
            let row = rows.all().get(usize::try_from(row).ok()?)?;
            row.cards.get(usize::try_from(column).ok()?).copied()
        };
        self.card(place())
    }

    pub fn album_at(&self, place: i32) -> Described {
        self.album(usize::try_from(place).ok())
    }

    /// Its `name`, the `cover` of its latest album, how many it has (`count`), and
    /// whether they were all `downloaded` from the server.
    pub fn artist_at(&self, place: i32) -> Described {
        let browsing = self.browsing();
        let records = browsing.records();
        let place = usize::try_from(place).ok();
        let Some(artist) = place.and_then(|place| records.artists().get(place)) else {
            return Described::default();
        };
        let albums = artist.albums.iter();
        let albums = albums.filter_map(|&album| records.albums().get(album));
        let tracks: Vec<_> = albums.flat_map(|album| records.tracks_of(album)).collect();
        let latest = artist.albums.first();
        let latest = latest.and_then(|&latest| records.albums().get(latest));
        let cover = latest
            .and_then(|album| records.face_of(album))
            .map(cover_of);
        Described::default()
            .text("name", &artist.name)
            .text_if("cover", cover.as_deref())
            .number("count", artist.albums.len())
            .with("downloaded", &browsing.are_downloaded(&tracks))
    }

    pub fn shown_at(&self, tab: i32, index: i32) -> i32 {
        let shown = touch::tab(tab).map_or(&[][..], |tab| self.browsing().shown(tab));
        let index = usize::try_from(index).ok();
        index_or_none(index.and_then(|index| shown.get(index)).copied())
    }

    /// Its `name`, the `covers` of its first albums, how many it has (`count`), how many
    /// `songs`, and whether they were all `downloaded` from the server.
    pub fn genre_at(&self, place: i32) -> Described {
        let browsing = self.browsing();
        let records = browsing.records();
        let place = usize::try_from(place).ok();
        let Some(genre) = place.and_then(|place| records.genres().get(place)) else {
            return Described::default();
        };
        let covers: Vec<_> = records.faces_of_genre(genre).iter().map(cover_of).collect();
        let songs = genre.songs.iter().filter_map(|song| records.find(song));
        let songs: Vec<_> = songs.cloned().collect();
        Described::default()
            .text("name", &genre.name)
            .texts("covers", &covers)
            .number("count", genre.albums.len())
            .number("songs", songs.len())
            .with("downloaded", &browsing.are_downloaded(&songs))
    }

    pub fn album_of_genre(&self, genre: i32, index: i32) -> Described {
        let place = || {
            let genres = self.browsing().records().genres();
            let genre = genres.get(usize::try_from(genre).ok()?)?;
            genre.albums.get(usize::try_from(index).ok()?).copied()
        };
        self.album(place())
    }

    pub fn album_of(&self, artist: i32, index: i32) -> Described {
        let place = || {
            let artists = self.browsing().records().artists();
            let artist = artists.get(usize::try_from(artist).ok()?)?;
            artist.albums.get(usize::try_from(index).ok()?).copied()
        };
        self.album(place())
    }

    /// Its `title`, its `artist` when the album has several, its `number` in the
    /// album, its `length` in seconds, whether it is the one that plays (`playing`), and
    /// whether it was `downloaded` from the server.
    pub fn song_of(&self, album: i32, index: i32) -> Described {
        let find = || {
            let albums = self.browsing().records().albums();
            let album = albums.get(usize::try_from(album).ok()?)?;
            Some((album, album.songs.get(usize::try_from(index).ok()?)?))
        };
        let Some((album, song)) = find() else {
            return Described::default();
        };
        let artist = song.artist.as_deref();
        let artist = artist.filter(|_| song.artist != album.artist);
        let number = song.track.map(|number| number.to_string());
        let playing = self.rust().stage.playing.song();
        let is_playing = playing.is_some_and(|track| track.song().id == song.id);
        Described::default()
            .text("title", &song.title)
            .text_if("artist", artist)
            .text_if("number", number.as_deref())
            .with("length", &song.length.as_secs_f64())
            .with("playing", &is_playing)
            .with("downloaded", &self.browsing().is_downloaded(&song.id))
    }

    /// Its `title`, unless it is the list of the listener; the `covers` of its first
    /// albums; how many songs it has (`count`), its `length` in seconds, and whether they
    /// were all `downloaded` from the server.
    pub fn playlist_at(&self, place: i32) -> Described {
        let records = self.browsing().records();
        let place = usize::try_from(place).ok();
        let Some(playlist) = place.and_then(|place| records.playlists().get(place)) else {
            return Described::default();
        };
        let covers: Vec<_> = playlist.faces.iter().map(cover_of).collect();
        let songs = playlist.tracks.iter().map(Track::song);
        let length: Duration = songs.map(|song| song.length).sum();
        Described::default()
            .text_if("title", playlist.title.as_deref())
            .texts("covers", &covers)
            .number("count", playlist.tracks.len())
            .with(
                "downloaded",
                &self.browsing().are_downloaded(&playlist.tracks),
            )
            .with("length", &length.as_secs_f64())
    }

    /// Its `title`, its `artist`, its `album` and the `cover` of that; its `length` in
    /// seconds, whether it is the one that plays (`playing`), and whether it was
    /// `downloaded` from the server.
    pub fn listed_at(&self, playlist: i32, index: i32) -> Described {
        let records = self.browsing().records();
        let find = || {
            let playlist = records.playlists().get(usize::try_from(playlist).ok()?)?;
            playlist.tracks.get(usize::try_from(index).ok()?)
        };
        self.away_from_album(find())
    }

    /// The same, among all the songs.
    pub fn song_at(&self, index: i32) -> Described {
        let records = self.browsing().records();
        let song = usize::try_from(index).ok();
        let song = song.and_then(|index| records.songs().get(index));
        self.away_from_album(song.and_then(|song| records.find(song)))
    }

    fn away_from_album(&self, track: Option<&Track>) -> Described {
        let records = self.browsing().records();
        let Some(track) = track else {
            return Described::default();
        };
        let song = track.song();
        let cover = records.face_of_song(song).map(cover_of);
        let playing = self.rust().stage.playing.song();
        Described::default()
            .text("title", &song.title)
            .text_if("artist", song.artist.as_deref())
            .text_if("album", song.album.as_deref())
            .text_if("cover", cover.as_deref())
            .with("length", &song.length.as_secs_f64())
            .with(
                "playing",
                &playing.is_some_and(|it| it.song().id == song.id),
            )
            .with("downloaded", &self.browsing().is_downloaded(&song.id))
    }

    /// How many lines the downloads have, or those of the album that is open if this
    /// `is_open`.
    pub fn kept_count(&self, is_open: bool) -> i32 {
        number(self.kept_lines(is_open).len())
    }

    fn kept_lines(&self, is_open: bool) -> Cow<'_, [Line]> {
        let shelf = self.browsing().kept().shelf();
        match shelf.open_set() {
            Some(set) if is_open => shelf.lines_of(Some(set)),
            None if is_open => Cow::default(),
            _ => shelf.lines_of(None),
        }
    }

    /// A line of those: its `name`, its `artist` and its `picture`; and for an album how
    /// many songs it has (`count`) and their `size`, for a book its `size`, for a podcast how many `episodes` and their `size`, or for a song its `number` in the
    /// album that is open, and what `DownloadWords` tells.
    pub fn kept_at(&self, is_open: bool, place: i32) -> Described {
        let browsing = self.browsing();
        let lines = self.kept_lines(is_open);
        let line = usize::try_from(place).ok().and_then(|it| lines.get(it));
        let Some(line) = line else {
            return Described::default();
        };
        let songs = browsing.kept().of(line);
        let Some(first) = songs.first() else {
            return Described::default();
        };
        let picture = browsing.records().face_of_song(&first.song).map(cover_of);
        let told = Described::default().text_if("picture", picture.as_deref());
        if let Line::Set(_) = line {
            let artist = first.song.album_artist.as_ref();
            let size: u64 = songs.iter().filter_map(|it| it.size).sum();
            let told = told
                .text("name", first.song.album.as_deref().unwrap_or_default())
                .text_if(
                    "artist",
                    artist.or(first.song.artist.as_ref()).map(|it| &**it),
                )
                .with("size", &(size as f64));
            return match first.song.kind {
                Kind::Book => told,
                Kind::Episode => told.number("episodes", songs.len()),
                Kind::Music => told.number("count", songs.len()),
            };
        }
        let track = first.song.track.filter(|_| is_open);
        let mut told = told
            .text("name", &first.song.title)
            .text_if("artist", first.song.artist.as_deref())
            .text_if("number", track.map(|it| it.to_string()).as_deref());
        if let Some(size) = first.size {
            told.put("size", &(size as f64));
        }
        put_progress(&mut told, first.progress);
        told
    }

    /// The line that has the focus.
    pub fn kept_place(&self) -> i32 {
        number(self.browsing().kept().shelf().place())
    }

    /// The focus is on what it offers.
    pub fn kept_on_action(&self) -> bool {
        self.browsing().kept().shelf().on_action()
    }

    pub fn kept_edition(&self) -> i32 {
        self.rust().stage.kept_edition()
    }

    /// What the downloads take, in bytes.
    pub fn kept_size(&self) -> f64 {
        let songs = self.browsing().kept().songs().iter();
        songs.filter_map(|it| it.size).sum::<u64>() as f64
    }

    pub fn free_space(&self) -> f64 {
        self.rust().stage.free_space() as f64
    }

    pub fn set_columns(self: Pin<&mut Self>, columns: i32) {
        let columns = usize::try_from(columns).unwrap_or(1);
        self.rust_mut().stage.browsing.set_columns(columns);
    }

    pub fn set_upright(self: Pin<&mut Self>, is_upright: bool) {
        self.rust_mut().stage.browsing.set_upright(is_upright);
    }
}
