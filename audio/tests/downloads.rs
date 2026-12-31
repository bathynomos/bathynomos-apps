//! Copies songs from a server that gives them as Navidrome does, and that goes away
//! in the middle.

use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use bathynomos_audio::browsing::{About, Action, Of, Section, Setting, Spot, Target};
use bathynomos_audio::covers::WIDEST;
use bathynomos_audio::options::{Choice, Deed};
use bathynomos_audio::records::Records;
use bathynomos_audio::sources::{Kept, Place, Sources, ToRead, Told};
use bathynomos_audio::stage::{self, News, Notice, Question, Stage};
use bathynomos_audio::track::{Location, Track};
use bathynomos_audio_core::downloads::{self, Copies, Copy, Downloads, Progress};
use bathynomos_audio_core::library::Song;
use bathynomos_audio_core::listing::Listing;
use bathynomos_audio_core::server::Trouble;
use bathynomos_audio_core::server::account::{Account, KEPT};
use bathynomos_audio_core::server::feeds::Feeds;
use bathynomos_audio_core::server::keys::Keyring;
use bathynomos_audio_core::server::subsonic;
use bathynomos_controller::buttons::Button;
use bathynomos_kit::servers::{Account as _, Servers};
use serde_json::{Value, json};

type TestResult = Result<(), Box<dyn std::error::Error>>;

const PATIENCE: Duration = Duration::from_secs(20);

/// What the server does, which a test may change at any time.
#[derive(Default)]
struct Shelf {
    /// `None` when it has the songs no more.
    song: Option<Vec<u8>>,
    /// Changes with the song. Some servers tell none.
    version: Option<String>,
    /// It hangs up after this many bytes of a song, once.
    cut_after: Option<usize>,
    /// It gives the songs slowly enough to be stopped.
    is_slow: bool,
    /// Another page answers in its place.
    is_hidden: bool,
    /// It does not name the artist of the album.
    has_no_album_artist: bool,
    /// It lets nobody in.
    is_closed: bool,
    /// It tells this size for the song `one`, whatever it has.
    told_size: Option<u64>,
    /// What was asked: the covers by their names, and the songs with where from.
    asked: Vec<String>,
}

type SharedShelf = Arc<Mutex<Shelf>>;

fn lock(shelf: &SharedShelf) -> MutexGuard<'_, Shelf> {
    shelf.lock().unwrap_or_else(PoisonError::into_inner)
}

fn serve(shelf: &SharedShelf) -> std::io::Result<String> {
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let address = format!("http://{}", listener.local_addr()?);
    let shelf = Arc::clone(shelf);
    thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            // A client that leaves early fails its own test.
            let _ = reply(stream, &shelf);
        }
    });
    Ok(address)
}

fn give(stream: &mut TcpStream, kind: &str, content: &str) -> std::io::Result<()> {
    let length = content.len();
    write!(
        stream,
        "HTTP/1.1 200 \r\nContent-Type: {kind}\r\nContent-Length: {length}\r\n\
         Connection: close\r\n\r\n{content}"
    )
}

fn reply(mut stream: TcpStream, shelf: &SharedShelf) -> std::io::Result<()> {
    let (mut target, mut range, mut version) = (String::new(), 0..0, None);
    for line in BufReader::new(stream.try_clone()?).lines() {
        let line = line?;
        let Some((name, value)) = line.split_once(": ") else {
            if line.is_empty() {
                break;
            }
            target = line.split(' ').nth(1).unwrap_or_default().to_owned();
            continue;
        };
        match name.to_ascii_lowercase().as_str() {
            "range" => {
                let mut ends = value.trim_start_matches("bytes=").split('-');
                let mut end = || ends.next()?.parse::<usize>().ok();
                range = end().unwrap_or_default()..end().unwrap_or_default() + 1;
            }
            "if-range" => version = Some(value.to_owned()),
            _ => {}
        }
    }
    if lock(shelf).is_hidden {
        return give(&mut stream, "text/html", "Sign in to the hotel");
    }
    if lock(shelf).is_closed {
        lock(shelf).asked.push("nothing".to_owned());
        return write!(
            stream,
            "HTTP/1.1 401 \r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
        );
    }
    let (path, query) = target.split_once('?').unwrap_or_default();
    let id = query
        .split("&id=")
        .nth(1)
        .and_then(|it| it.split('&').next());
    let id = id.unwrap_or_default();
    let answer = |status: &str, name: &str, content: Value| {
        json!({ "subsonic-response": { "status": status, name: content } }).to_string()
    };
    match path {
        "/rest/stream" => give_song(&mut stream, shelf, id, range, version),
        "/rest/getCoverArt" => {
            lock(shelf).asked.push(id.to_owned());
            give(&mut stream, "image/jpeg", "a cover")
        }
        "/rest/getLyricsBySongId" => {
            let line = json!({ "start": 1000, "value": "La la" });
            let words = json!({ "structuredLyrics": [{ "synced": true, "line": [line] }] });
            let words = answer("ok", "lyricsList", words);
            give(&mut stream, "application/json", &words)
        }
        "/rest/search3" => {
            let artist = (!lock(shelf).has_no_album_artist).then_some("Ada");
            let songs = [("one", 1), ("two", 2)].map(|(id, track)| {
                json!({
                    "id": id, "title": id, "track": track, "artist": "Ada",
                    "album": "Tides", "albumId": "tides", "displayAlbumArtist": artist
                })
            });
            let is_first = query.contains("songOffset=0");
            let songs = if is_first { &songs[..] } else { &[] };
            let songs = answer("ok", "searchResult3", json!({ "song": songs }));
            give(&mut stream, "application/json", &songs)
        }
        _ => {
            let error = answer("failed", "error", json!({ "code": 0 }));
            give(&mut stream, "application/json", &error)
        }
    }
}

fn give_song(
    stream: &mut TcpStream,
    shelf: &SharedShelf,
    id: &str,
    range: Range<usize>,
    asked: Option<String>,
) -> std::io::Result<()> {
    let (song, version, told_size, cut_after, is_slow) = {
        let mut shelf = lock(shelf);
        shelf.asked.push(format!("{id} from {}", range.start));
        let cut_after = shelf.cut_after.take();
        (
            shelf.song.clone(),
            shelf.version.clone(),
            shelf.told_size.filter(|_| id == "one"),
            cut_after,
            shelf.is_slow,
        )
    };
    let Some(song) = song else {
        let error = r#"{"subsonic-response":{"status":"failed","error":{"code":70}}}"#;
        return give(stream, "application/json", error);
    };
    let is_same = asked.is_none() || asked == version;
    let part = if is_same {
        range.start..range.end.min(song.len())
    } else {
        0..song.len()
    };
    if is_same {
        let size = told_size.unwrap_or(song.len() as u64);
        let (start, end) = (part.start, part.end - 1);
        write!(
            stream,
            "HTTP/1.1 206 \r\nContent-Range: bytes {start}-{end}/{size}\r\n"
        )?;
    } else {
        write!(stream, "HTTP/1.1 200 \r\n")?;
    }
    let length = part.len();
    if let Some(version) = version {
        write!(stream, "Last-Modified: {version}\r\n")?;
    }
    write!(
        stream,
        "Content-Type: audio/flac\r\nContent-Length: {length}\r\nConnection: close\r\n\r\n"
    )?;
    let until = cut_after.map_or(part.end, |cut| part.end.min(part.start + cut));
    for part in song[part.start..until].chunks(64 << 10) {
        stream.write_all(part)?;
        if is_slow {
            thread::sleep(Duration::from_millis(20));
        }
    }
    Ok(())
}

fn sound(seed: usize) -> Vec<u8> {
    (0..3_000_000).map(|at| ((at * seed) >> 7) as u8).collect()
}

fn shelf(song: Vec<u8>) -> SharedShelf {
    Arc::new(Mutex::new(Shelf {
        song: Some(song),
        version: Some("Monday".to_owned()),
        ..Shelf::default()
    }))
}

/// One of an album, which all have a cover of their own there, the same.
fn song(id: &str) -> Song {
    Song {
        id: id.to_owned(),
        title: "Low tide".to_owned(),
        album: Some("Tides".to_owned()),
        length: Duration::from_millis(185_500),
        cover: Some(format!("cover-{id}")),
        ..Song::default()
    }
}

fn account_of(listener: &str, address: &str) -> serde_json::Result<Account> {
    let server = subsonic::Account::new(address, listener, "secret");
    serde_json::from_value(json!({
        "server": "Navidrome", "name": listener, "address": address,
        "access": { "subsonic": server }
    }))
}

fn account(address: &str) -> serde_json::Result<Account> {
    account_of("Ada", address)
}

/// What the application calls something of the server of this listener.
fn named(account: &Account, name: &str) -> String {
    format!("{}/{name}", account.owner())
}

/// The downloads of a listener, by the names that their server gives.
struct Opened {
    downloads: Arc<Downloads>,
    account: Account,
}

fn open(directory: &Path, account: &Account) -> Opened {
    let state = directory.join("state");
    let linked = Servers::open(state.join(KEPT)).link(account.clone(), None);
    assert!(linked.is_ok(), "{linked:?}");
    let downloads = downloads::open(&state, directory.to_owned(), WIDEST);
    downloads.be([account]);
    Opened {
        downloads,
        account: account.clone(),
    }
}

impl Opened {
    fn add(&self, songs: Vec<Song>) {
        let songs = songs.into_iter().map(|song| Song {
            id: named(&self.account, &song.id),
            cover: song.cover.map(|cover| named(&self.account, &cover)),
            ..song
        });
        self.downloads.add(songs.collect());
    }

    fn remove(&self, songs: &[&str]) {
        let songs = songs.iter().map(|song| named(&self.account, song));
        self.downloads.remove(songs.collect());
    }

    fn progress<const N: usize>(&self, songs: [&str; N]) -> Option<Progress> {
        let songs = songs.map(|song| named(&self.account, song));
        let songs = songs.iter().map(String::as_str);
        self.downloads.copies().progress(songs)
    }

    fn of(&self, song: &str) -> Option<Copy> {
        self.downloads.copies().of(&named(&self.account, song))
    }

    fn cover(&self, name: &str) -> Option<PathBuf> {
        self.downloads.copies().cover(&named(&self.account, name))
    }

    /// Those that are whole.
    fn songs(&self) -> Vec<String> {
        let owner = self.account.owner();
        let songs = self.downloads.copies().songs(&owner).into_iter();
        songs
            .map(|song| song.id.replace(&format!("{owner}/"), ""))
            .collect()
    }

    fn resume(&self) {
        self.downloads.resume(&self.account.owner());
    }
}

fn progress(downloads: &Opened, song: &str) -> Option<Progress> {
    downloads.progress([song])
}

fn is_done(downloads: &Opened, song: &str) -> bool {
    progress(downloads, song) == Some(Progress::Done)
}

fn is_begun(downloads: &Opened, song: &str) -> bool {
    matches!(progress(downloads, song), Some(Progress::Copying(part)) if part > 0.2)
}

fn wait(is_there: impl Fn() -> bool) {
    let start = Instant::now();
    while !is_there() {
        assert!(start.elapsed() < PATIENCE, "nothing comes");
        thread::sleep(Duration::from_millis(5));
    }
}

fn paths(directory: &Path) -> Vec<PathBuf> {
    let entries = fs::read_dir(directory).into_iter().flatten().flatten();
    entries.map(|entry| entry.path()).collect()
}

/// The directories of the listeners, which are beside the state.
fn listeners(directory: &Path) -> Vec<PathBuf> {
    let mut all = paths(directory);
    all.retain(|it| !it.ends_with("state"));
    all
}

/// What is in a directory of the only listener.
fn kept(directory: &Path, name: &str) -> Vec<PathBuf> {
    let listeners = listeners(directory);
    assert!(listeners.len() < 2);
    let listener = listeners.first().map(|it| paths(&it.join(name)));
    listener.unwrap_or_default()
}

/// The content of the file that plays.
fn heard(downloads: &Opened, song: &str) -> Result<Vec<u8>, Box<dyn std::error::Error>> {
    let copy = downloads.of(song).ok_or("the song is not here")?;
    Ok(fs::read(copy.file)?)
}

#[test]
fn a_song_goes_on_where_it_was_cut_and_plays_without_the_server() -> TestResult {
    let directory = tempfile::tempdir()?;
    let shelf = shelf(sound(7));
    lock(&shelf).cut_after = Some(1_000_000);
    let account = account(&serve(&shelf)?)?;
    let downloads = open(directory.path(), &account);
    downloads.add(vec![song("one")]);
    assert!(downloads.of("one").is_none());
    wait(|| is_done(&downloads, "one"));
    let asked = ["cover-one", "one from 0", "one from 1000000"];
    assert_eq!(lock(&shelf).asked, asked);
    drop(downloads);

    // Another run of the application, without the server.
    lock(&shelf).song = None;
    let downloads = open(directory.path(), &account);
    wait(|| is_done(&downloads, "one"));
    assert_eq!(downloads.songs(), ["one"]);
    assert_eq!(heard(&downloads, "one")?, sound(7));
    let copy = downloads.of("one").ok_or("the song is not here")?;
    let words = copy.lyrics()?.ok_or("no words")?;
    assert_eq!(words.lines()[0].at, Duration::from_secs(1));
    let cover = downloads.cover("cover-one").ok_or("no cover")?;
    assert_eq!(fs::read(cover)?, b"a cover");
    assert_eq!(lock(&shelf).asked.len(), 3);
    Ok(())
}

#[test]
fn a_song_replaced_on_the_server_is_copied_from_its_beginning() -> TestResult {
    for version in [Some("Tuesday"), None] {
        let directory = tempfile::tempdir()?;
        let shelf = shelf(sound(7));
        {
            let mut shelf = lock(&shelf);
            shelf.is_slow = true;
            shelf.version = version.map(|_| "Monday".to_owned());
        }
        let account = account(&serve(&shelf)?)?;
        let downloads = open(directory.path(), &account);
        downloads.add(vec![song("one")]);
        wait(|| is_begun(&downloads, "one"));
        drop(downloads);
        let other = [sound(11), sound(3)].concat();
        {
            let mut shelf = lock(&shelf);
            shelf.song = Some(other.clone());
            shelf.version = version.map(str::to_owned);
            shelf.is_slow = false;
        }
        let downloads = open(directory.path(), &account);
        wait(|| is_done(&downloads, "one"));
        assert!(heard(&downloads, "one")? == other);
    }
    Ok(())
}

#[test]
fn an_album_has_its_cover_once_and_is_copied_in_its_order() -> TestResult {
    let directory = tempfile::tempdir()?;
    let shelf = shelf(sound(7));
    let account = account(&serve(&shelf)?)?;
    let downloads = open(directory.path(), &account);
    let ids = ["b", "a", "c"];
    downloads.add(ids.map(song).into());
    assert_eq!(downloads.progress(ids), Some(Progress::Waiting));
    assert_eq!(downloads.progress(["a", "other"]), None);
    assert_eq!(downloads.progress([]), None);
    wait(|| downloads.progress(ids) == Some(Progress::Done));
    let asked = lock(&shelf).asked.clone();
    let songs = asked.iter().filter(|it| it.ends_with("from 0"));
    let songs: Vec<_> = songs.collect();
    assert_eq!(songs, ["b from 0", "a from 0", "c from 0"]);
    let done = downloads.songs();
    assert_eq!(done, ids);
    assert_eq!(kept(directory.path(), "covers").len(), 1);

    // It stays for the songs that are left.
    downloads.remove(&["a", "b"]);
    wait(|| kept(directory.path(), "songs").len() == 1);
    assert!(
        downloads
            .cover("cover-c")
            .is_some_and(|cover| cover.exists())
    );
    assert_eq!(downloads.progress(ids), None);
    downloads.remove(&["c"]);
    wait(|| kept(directory.path(), "covers").is_empty());
    assert!(downloads.songs().is_empty());
    Ok(())
}

#[test]
fn what_was_asked_for_is_not_forgotten_when_the_application_ends() -> TestResult {
    let directory = tempfile::tempdir()?;
    let shelf = shelf(sound(7));
    lock(&shelf).is_slow = true;
    let account = account(&serve(&shelf)?)?;
    let downloads = open(directory.path(), &account);
    let ids = ["d", "c", "b", "a"];
    downloads.add(ids.map(song).into());
    wait(|| is_begun(&downloads, "d"));
    downloads.remove(&["b"]);
    drop(downloads);
    lock(&shelf).is_slow = false;
    lock(&shelf).asked.clear();
    let downloads = open(directory.path(), &account);
    wait(|| is_done(&downloads, "a"));
    let asked = lock(&shelf).asked.clone();
    assert!(!asked[0].ends_with("from 0"), "{asked:?}");
    let songs = downloads.songs();
    assert_eq!(songs, ["d", "c", "a"]);
    assert_eq!(heard(&downloads, "d")?, sound(7));
    assert_eq!(kept(directory.path(), "songs").len(), 3);
    Ok(())
}

#[test]
fn a_song_removed_before_the_downloads_are_read_does_not_come_back() -> TestResult {
    let directory = tempfile::tempdir()?;
    let shelf = shelf(sound(7));
    let account = account(&serve(&shelf)?)?;
    let downloads = open(directory.path(), &account);
    downloads.add(vec![song("one")]);
    wait(|| is_done(&downloads, "one"));
    downloads.downloads.be([&account]);
    downloads.add(vec![song("one")]);
    downloads.remove(&["one"]);
    wait(|| kept(directory.path(), "songs").is_empty());
    assert_eq!(progress(&downloads, "one"), None);
    Ok(())
}

#[test]
fn a_song_asked_for_again_as_soon_as_it_is_cancelled_is_whole() -> TestResult {
    let directory = tempfile::tempdir()?;
    let shelf = shelf(sound(7));
    lock(&shelf).is_slow = true;
    let account = account(&serve(&shelf)?)?;
    let downloads = open(directory.path(), &account);
    for _ in 0..3 {
        downloads.add(vec![song("one")]);
        wait(|| is_begun(&downloads, "one"));
        downloads.remove(&["one"]);
        downloads.add(vec![song("one")]);
        downloads.remove(&["one"]);
    }
    downloads.add(vec![song("one")]);
    wait(|| is_done(&downloads, "one"));
    assert_eq!(heard(&downloads, "one")?, sound(7));
    assert!(downloads.cover("cover-one").is_some());
    Ok(())
}

#[test]
fn names_that_lead_elsewhere_stay_in_the_directory() -> TestResult {
    let directory = tempfile::tempdir()?;
    let shelf = shelf(sound(7));
    let address = serve(&shelf)?;
    let account = account_of("../../Ada", &address)?;
    let downloads = open(&directory.path().join("songs"), &account);
    let strange = Song {
        cover: Some("../../cover".to_owned()),
        ..song("../../../one")
    };
    downloads.add(vec![strange.clone(), song("ONE"), song("one")]);
    let ids = [&*strange.id, "ONE", "one"];
    wait(|| downloads.progress(ids) == Some(Progress::Done));
    assert_eq!(fs::read_dir(directory.path())?.count(), 1);
    assert_eq!(kept(&directory.path().join("songs"), "songs").len(), 3);
    downloads.remove(&["..", ""]);
    downloads.add(vec![song("after")]);
    wait(|| is_done(&downloads, "after"));
    assert!(is_done(&downloads, "one"));
    Ok(())
}

#[test]
fn each_listener_has_their_own_downloads() -> TestResult {
    let directory = tempfile::tempdir()?;
    let shelf = shelf(sound(7));
    let address = serve(&shelf)?;
    let (ada, bo) = (account(&address)?, account_of("Bo", &address)?);
    let of_ada = open(directory.path(), &ada);
    let of_bo = Opened {
        downloads: Arc::clone(&of_ada.downloads),
        account: bo.clone(),
    };
    of_ada.add(vec![song("one")]);
    wait(|| is_done(&of_ada, "one"));
    let night = Listing {
        id: Some("night".to_owned()),
        title: Some("Night".to_owned()),
        songs: vec!["one".to_owned()],
    };
    let copies = of_ada.downloads.copies();
    copies.keep_playlists(&ada.owner(), vec![night.clone()]);
    of_ada.downloads.be([&bo]);
    assert!(of_ada.of("one").is_none() && of_ada.songs().is_empty());
    of_bo.add(vec![song("other")]);
    wait(|| is_done(&of_bo, "other"));
    assert_eq!(of_bo.songs(), ["other"]);
    of_ada.downloads.be([]);
    assert!(of_bo.songs().is_empty() && of_bo.cover("cover-other").is_none());
    of_bo.add(vec![song("third")]);
    assert_eq!(progress(&of_bo, "third"), None);
    // Signed in again, with another token.
    of_ada.downloads.be([&account_of("ada", &address)?]);
    wait(|| is_done(&of_ada, "one"));
    assert_eq!(of_ada.songs(), ["one"]);
    assert_eq!(copies.playlists(&ada.owner()), [night]);
    assert_eq!(copies.playlists(&bo.owner()), []);
    let count = || listeners(directory.path()).len();
    assert_eq!(count(), 2);
    of_ada.downloads.forget(&ada.owner());
    assert!(of_ada.songs().is_empty());
    wait(|| count() == 1);
    Ok(())
}

#[test]
fn a_server_that_is_off_does_not_hold_the_downloads_of_another() -> TestResult {
    let directory = tempfile::tempdir()?;
    let (off, on) = (shelf(sound(7)), shelf(sound(3)));
    lock(&off).is_hidden = true;
    let (ada, bo) = (account(&serve(&off)?)?, account_of("Bo", &serve(&on)?)?);
    let of_ada = open(directory.path(), &ada);
    let of_bo = Opened {
        downloads: Arc::clone(&of_ada.downloads),
        account: bo.clone(),
    };
    of_ada.downloads.be([&ada, &bo]);
    // The two servers give them the same names.
    of_ada.add(vec![song("one")]);
    of_bo.add(vec![song("one")]);
    wait(|| is_done(&of_bo, "one"));
    assert_eq!(progress(&of_ada, "one"), Some(Progress::Waiting));
    let both = [named(&ada, "one"), named(&bo, "one")];
    let copies = of_ada.downloads.copies();
    let progress = || copies.progress(both.iter().map(String::as_str));
    assert_eq!(progress(), Some(Progress::Waiting));
    let asked = copies.all().into_iter().map(|it| it.song.id);
    assert_eq!(asked.collect::<Vec<_>>(), both);

    lock(&off).is_hidden = false;
    of_ada.resume();
    wait(|| progress() == Some(Progress::Done));
    assert!(heard(&of_ada, "one")? == sound(7) && heard(&of_bo, "one")? == sound(3));
    Ok(())
}

#[test]
fn a_song_without_room_leaves_the_others_and_is_copied_once_one_is_removed() -> TestResult {
    let directory = tempfile::tempdir()?;
    let shelf = shelf(sound(7));
    lock(&shelf).told_size = Some(1 << 60);
    let account = account(&serve(&shelf)?)?;
    let downloads = open(directory.path(), &account);
    let ids = ["one", "two"];
    downloads.add(ids.map(song).into());
    wait(|| downloads.progress(ids) == Some(Progress::NoRoom));
    assert!(is_done(&downloads, "two"));
    lock(&shelf).told_size = None;
    downloads.remove(&["other"]);
    wait(|| downloads.progress(ids) == Some(Progress::Done));
    Ok(())
}

#[test]
fn a_song_that_the_server_has_no_more_does_not_hold_up_the_others() -> TestResult {
    let directory = tempfile::tempdir()?;
    let shelf = shelf(sound(7));
    lock(&shelf).song = None;
    let account = account(&serve(&shelf)?)?;
    let downloads = open(directory.path(), &account);
    downloads.add(vec![song("one")]);
    wait(|| progress(&downloads, "one") == Some(Progress::Gone));
    lock(&shelf).song = Some(sound(7));
    downloads.add(vec![song("two")]);
    wait(|| is_done(&downloads, "two"));
    assert_eq!(downloads.progress(["one", "two"]), Some(Progress::Gone));
    Ok(())
}

#[test]
fn a_page_in_place_of_the_server_is_not_kept() -> TestResult {
    let directory = tempfile::tempdir()?;
    let shelf = shelf(sound(7));
    lock(&shelf).is_hidden = true;
    let account = account(&serve(&shelf)?)?;
    let downloads = open(directory.path(), &account);
    downloads.add(vec![song("one")]);
    thread::sleep(Duration::from_millis(200));
    assert_eq!(progress(&downloads, "one"), Some(Progress::Waiting));
    lock(&shelf).is_hidden = false;
    downloads.resume();
    wait(|| is_done(&downloads, "one"));
    let copy = downloads.of("one").ok_or("the song is not here")?;
    assert!(copy.lyrics()?.is_some());
    assert!(downloads.cover("cover-one").is_some());
    Ok(())
}

#[test]
fn an_account_that_is_refused_is_not_tried_again() -> TestResult {
    let directory = tempfile::tempdir()?;
    let shelf = shelf(sound(7));
    lock(&shelf).is_closed = true;
    let account = account(&serve(&shelf)?)?;
    let downloads = open(directory.path(), &account);
    downloads.add(vec![song("one"), song("two")]);
    wait(|| !lock(&shelf).asked.is_empty());
    for _ in 0..3 {
        thread::sleep(Duration::from_millis(100));
        downloads.resume();
        downloads.add(vec![song("three")]);
    }
    assert_eq!(lock(&shelf).asked, ["nothing"]);
    assert_eq!(progress(&downloads, "one"), Some(Progress::Refused));

    // The listener signs in again.
    lock(&shelf).is_closed = false;
    downloads.downloads.be([&account]);
    let ids = ["one", "two", "three"];
    wait(|| downloads.progress(ids) == Some(Progress::Done));
    Ok(())
}

/// Follows the server of this listener, and what was copied from it. The records come
/// each time that they change.
fn follow(account: &Account, copies: &Copies) -> std::io::Result<(Sources, Receiver<Records>)> {
    let (tell, news) = mpsc::channel();
    let tell = Mutex::new(tell);
    let tell = move |told| {
        if let Told::Records { records, .. } = told {
            let tell = tell.lock().unwrap_or_else(PoisonError::into_inner);
            // The test may have ended.
            let _ = tell.send(*records);
        }
    };
    let sources = Sources::open(
        Place::Directories(Vec::new()),
        vec![ToRead {
            account: account.clone(),
            listed: vec![(named(account, "one"), true)],
        }],
        Vec::new(),
        Kept {
            copies: copies.clone(),
            keys: Keyring::default(),
            feeds: Arc::new(Feeds::open(PathBuf::new())),
            covers: None,
        },
        PATIENCE,
        Arc::new(tell),
    )?;
    Ok((sources, news))
}

/// Waits for records with so many songs.
fn records_of(news: &Receiver<Records>, count: usize) -> Result<Records, RecvTimeoutError> {
    loop {
        let records = news.recv_timeout(PATIENCE)?;
        if records.all().len() == count {
            return Ok(records);
        }
    }
}

#[test]
fn without_the_server_there_is_what_was_copied() -> TestResult {
    let directory = tempfile::tempdir()?;
    let shelf = shelf(sound(7));
    let account = account(&serve(&shelf)?)?;
    let downloads = open(directory.path(), &account);
    downloads.add(vec![song("one"), song("two")]);
    wait(|| is_done(&downloads, "two"));
    let listing = |title: &str, songs: &[&str]| Listing {
        id: Some(title.to_owned()),
        title: Some(title.to_owned()),
        songs: songs.iter().map(|song| named(&account, song)).collect(),
    };
    let night = listing("Night", &["gone", "two", "one"]);
    let playlists = vec![night, listing("Day", &["gone"])];
    let copies = downloads.downloads.copies();
    copies.keep_playlists(&account.owner(), playlists);
    drop(downloads);

    // Another run of the application.
    lock(&shelf).is_hidden = true;
    let downloads = open(directory.path(), &account);
    wait(|| is_done(&downloads, "two"));
    let (sources, news) = follow(&account, downloads.downloads.copies())?;
    let records = records_of(&news, 2)?;
    let playlists = records.playlists().iter();
    let playlists: Vec<_> = playlists
        .map(|it| (it.title.as_deref(), it.tracks.len()))
        .collect();
    // The server is still to be told that the first is in the list.
    assert_eq!(playlists, [(None, 1), (Some("Night"), 2)]);
    let track = records
        .find(&named(&account, "one"))
        .ok_or("the song is not here")?;
    assert!(track.server().is_some());
    assert_eq!(fs::read(address_of(track))?, sound(7));
    assert_eq!(track.cover(300)?.as_deref(), Some(&b"a cover"[..]));
    assert!(track.lyrics()?.is_some());

    downloads.remove(&["two"]);
    sources.follow_copies();
    let after = records_of(&news, 1)?;
    assert_eq!(after.find(&named(&account, "one")), Some(track));
    downloads.remove(&["one"]);
    assert!(address_of(track).starts_with("http"));
    Ok(())
}

/// The application, whose listener is signed in to these servers.
fn start(
    directory: &Path,
    accounts: &[&Account],
) -> Result<(Stage, Receiver<News>), Box<dyn std::error::Error>> {
    let kept_in = directory.join("kept");
    let mut servers = Servers::open(kept_in.join(KEPT));
    for &account in accounts {
        servers.link(account.clone(), None)?;
    }
    let downloads = downloads::open(&kept_in, directory.join("downloads"), WIDEST);
    let (tell, news) = mpsc::channel();
    let tell = Mutex::new(tell);
    let tell = move |told| {
        let tell = tell.lock().unwrap_or_else(PoisonError::into_inner);
        // The test may have ended.
        let _ = tell.send(told);
    };
    let mut stage = Stage::default();
    let nowhere = Place::Directories(Vec::new());
    stage.start(nowhere, kept_in, downloads, "en", Arc::new(tell))?;
    until(&mut stage, &news, |stage| !stage.awaits_server())?;
    Ok((stage, news))
}

/// On the page of the only album.
fn at_the_album(
    directory: &Path,
    account: &Account,
) -> Result<(Stage, Receiver<News>), Box<dyn std::error::Error>> {
    let (mut stage, news) = start(directory, &[account])?;
    touch(&mut stage, Target::Entry(Section::Music));
    touch(&mut stage, Target::Cell(0));
    Ok((stage, news))
}

fn until(
    stage: &mut Stage,
    news: &Receiver<News>,
    is_there: impl Fn(&Stage) -> bool,
) -> Result<(), RecvTimeoutError> {
    while !is_there(stage) {
        stage.learn(news.recv_timeout(PATIENCE)?);
    }
    Ok(())
}

fn touch(stage: &mut Stage, target: Target) {
    stage.touch(stage::Target::Browsing(target), Button::Confirm);
}

/// Among the options that are open.
fn choose(stage: &mut Stage, deed: Deed) -> TestResult {
    let options = stage.browsing.options().ok_or("no options")?;
    let mut choices = options.choices.all().iter();
    let place = choices.position(|choice| *choice == Choice::Download(deed));
    touch(stage, Target::Choice(place.ok_or("no such option")?));
    Ok(())
}

/// Those that the options that are open have.
fn deeds(stage: &Stage) -> Vec<Deed> {
    let options = stage.browsing.options();
    let choices = options.map_or(&[][..], |options| options.choices.all());
    let deeds = choices.iter().filter_map(|choice| match choice {
        Choice::Download(deed) => Some(*deed),
        _ => None,
    });
    deeds.collect()
}

const ALBUM: Of = Of::Album(0);
const BUTTON: Target = Target::Spot(Spot::Action(Action::Download));

fn is_all_done(stage: &Stage) -> bool {
    stage.browsing.progress_of(ALBUM) == Some(Progress::Done)
}

fn has_row(stage: &Stage) -> bool {
    let mut rows = stage.browsing.rows().all().iter();
    rows.any(|row| row.about == About::Downloaded)
}

#[test]
fn an_album_is_copied_then_removed_once_the_listener_is_sure() -> TestResult {
    let directory = tempfile::tempdir()?;
    let shelf = shelf(sound(7));
    let account = account(&serve(&shelf)?)?;
    let (mut stage, news) = at_the_album(directory.path(), &account)?;
    assert_eq!(stage.browsing.progress_of(ALBUM), None);
    touch(&mut stage, BUTTON);
    // The button tells it.
    assert_eq!(stage.take_notice(), None);
    until(&mut stage, &news, is_all_done)?;
    assert!(has_row(&stage));

    touch(&mut stage, BUTTON);
    assert_eq!(stage.question(), Some((Question::Removal, false)));
    assert_eq!(stage.removed(), 2);
    stage.press(Button::Confirm);
    assert!(stage.question().is_none() && is_all_done(&stage));
    touch(&mut stage, BUTTON);
    stage.press(Button::Right);
    stage.press(Button::Confirm);
    assert_eq!(stage.browsing.progress_of(ALBUM), None);
    assert!(!has_row(&stage));
    Ok(())
}

#[test]
fn a_download_is_given_up_from_the_options_and_keeps_what_is_whole() -> TestResult {
    let directory = tempfile::tempdir()?;
    let shelf = shelf(sound(7));
    let account = account(&serve(&shelf)?)?;
    let one = named(&account, "one");
    let (mut stage, news) = at_the_album(directory.path(), &account)?;
    stage.touch(
        stage::Target::Browsing(Target::Spot(Spot::Song(0))),
        Button::Menu,
    );
    choose(&mut stage, Deed::Start)?;
    assert_eq!(stage.take_notice(), Some(Notice::DownloadStarted));
    until(&mut stage, &news, |stage| {
        stage.browsing.is_downloaded(&one)
    })?;
    assert_eq!(stage.browsing.progress_of(ALBUM), None);

    lock(&shelf).song = None;
    touch(&mut stage, BUTTON);
    until(&mut stage, &news, |stage| {
        stage.browsing.progress_of(ALBUM) == Some(Progress::Gone)
    })?;
    stage.press(Button::Menu);
    assert_eq!(deeds(&stage), [Deed::Cancel, Deed::Remove]);
    choose(&mut stage, Deed::Cancel)?;
    assert_eq!(stage.browsing.progress_of(ALBUM), None);
    assert!(stage.browsing.is_downloaded(&one));

    // What is here can go too.
    stage.press(Button::Menu);
    assert_eq!(deeds(&stage), [Deed::Start, Deed::Remove]);
    choose(&mut stage, Deed::Remove)?;
    assert_eq!(stage.question(), Some((Question::Removal, false)));
    assert_eq!(stage.removed(), 1);
    stage.press(Button::Right);
    stage.press(Button::Confirm);
    assert!(!stage.browsing.is_downloaded(&one) && !has_row(&stage));
    stage.press(Button::Menu);
    assert_eq!(deeds(&stage), [Deed::Start]);
    Ok(())
}

#[test]
fn a_server_that_refuses_the_listener_is_left_without_the_others() -> TestResult {
    let directory = tempfile::tempdir()?;
    let (closed, open) = (shelf(sound(3)), shelf(sound(7)));
    lock(&closed).is_closed = true;
    let refused = account(&serve(&closed)?)?;
    let kept = account(&serve(&open)?)?;
    let (mut stage, news) = start(directory.path(), &[&refused, &kept])?;
    until(&mut stage, &news, |stage| {
        stage.trouble(&refused.owner()) == Some(Trouble::Refused)
    })?;
    assert_eq!(stage.trouble(&kept.owner()), None);
    touch(&mut stage, Target::Entry(Section::Music));
    touch(&mut stage, Target::Cell(0));
    touch(&mut stage, BUTTON);
    until(&mut stage, &news, is_all_done)?;

    stage.press(Button::Back);
    touch(&mut stage, Target::Entry(Section::Settings));
    touch(&mut stage, Target::Setting(Setting::Server(1)));
    assert_eq!(stage.question(), Some((Question::SignOut(1), false)));
    stage.press(Button::Back);
    touch(&mut stage, Target::Setting(Setting::SignOut(1)));
    assert_eq!(stage.question(), None);

    touch(&mut stage, Target::Setting(Setting::Server(0)));
    assert!(stage.linking().is_some());
    stage.press(Button::Back);
    assert!(stage.linking().is_none());
    touch(&mut stage, Target::Setting(Setting::SignOut(0)));
    assert_eq!(stage.question(), Some((Question::SignOut(0), false)));
    stage.press(Button::Right);
    stage.press(Button::Confirm);
    let owners = stage.servers().iter().map(|it| it.account.owner());
    assert_eq!(owners.collect::<Vec<_>>(), [kept.owner()]);
    assert_eq!(stage.browsing.setting(), Setting::Server(0));
    until(&mut stage, &news, |stage| !stage.awaits_server())?;
    assert!(is_all_done(&stage));
    Ok(())
}

fn address_of(track: &Track) -> String {
    match track.location() {
        Location::Address(address) => address,
        Location::Server(..) => String::new(),
    }
}

/// The songs of each album.
fn songs(stage: &Stage) -> Vec<Vec<String>> {
    let albums = stage.browsing.records().albums().iter();
    let songs = albums.map(|it| it.songs.iter().map(|song| song.id.clone()).collect());
    songs.collect()
}

/// To link them in another order.
fn unlink(directory: &Path) -> std::io::Result<()> {
    fs::remove_file(directory.join("kept").join(KEPT))
}

#[test]
fn what_two_servers_have_is_played_from_the_one_that_it_was_copied_from() -> TestResult {
    let directory = tempfile::tempdir()?;
    let shelves = [shelf(sound(3)), shelf(sound(7))];
    let ada = account(&serve(&shelves[0])?)?;
    let bo = account_of("Bo", &serve(&shelves[1])?)?;
    let (mut stage, news) = at_the_album(directory.path(), &bo)?;
    let one = named(&bo, "one");
    stage.touch(
        stage::Target::Browsing(Target::Spot(Spot::Song(0))),
        Button::Menu,
    );
    choose(&mut stage, Deed::Start)?;
    until(&mut stage, &news, |stage| {
        stage.browsing.is_downloaded(&one)
    })?;
    drop(stage);
    unlink(directory.path())?;

    let (mut stage, news) = start(directory.path(), &[&ada, &bo])?;
    until(&mut stage, &news, |stage| {
        stage.browsing.records().find(&one).is_some()
    })?;
    let two = named(&ada, "two");
    assert_eq!(songs(&stage), [[one.clone(), two.clone()]]);
    let copies = directory.path().join("downloads");
    let listeners = || fs::read_dir(&copies).map_or(0, Iterator::count);
    assert_eq!(listeners(), 1);

    touch(&mut stage, Target::Entry(Section::Settings));
    touch(&mut stage, Target::Setting(Setting::Server(1)));
    stage.press(Button::Right);
    stage.press(Button::Confirm);
    until(&mut stage, &news, |stage| {
        stage.browsing.records().find(&one).is_none()
    })?;
    assert_eq!(songs(&stage), [[named(&ada, "one"), two]]);
    wait(|| listeners() == 0);
    Ok(())
}

#[test]
fn an_album_without_an_artist_changes_servers_as_a_whole() -> TestResult {
    let directory = tempfile::tempdir()?;
    let shelves = [shelf(sound(3)), shelf(sound(7))];
    for shelf in &shelves {
        lock(shelf).has_no_album_artist = true;
    }
    let ada = account(&serve(&shelves[0])?)?;
    let bo = account_of("Bo", &serve(&shelves[1])?)?;
    let of = |account| ["one", "two"].map(|song| named(account, song));
    let of_bo = open(&directory.path().join("downloads"), &bo);
    of_bo.add(vec![song("one")]);
    wait(|| is_done(&of_bo, "one"));
    let (mut stage, news) = start(directory.path(), &[&ada, &bo])?;
    until(&mut stage, &news, |stage| {
        stage.browsing.is_downloaded(&named(&bo, "one"))
    })?;
    while let Ok(news) = news.recv_timeout(Duration::from_millis(200)) {
        stage.learn(news);
    }
    assert_eq!(songs(&stage), [of(&ada)]);
    drop(stage);

    of_bo.add(vec![song("two")]);
    wait(|| is_done(&of_bo, "two"));
    let (mut stage, news) = start(directory.path(), &[])?;
    until(&mut stage, &news, |stage| songs(stage) == [of(&bo)])?;
    Ok(())
}

#[test]
fn an_album_without_an_artist_that_two_servers_were_copied_from_stays_whole() -> TestResult {
    let directory = tempfile::tempdir()?;
    let shelves = [shelf(sound(3)), shelf(sound(7))];
    for shelf in &shelves {
        lock(shelf).has_no_album_artist = true;
    }
    let ada = account(&serve(&shelves[0])?)?;
    let bo = account_of("Bo", &serve(&shelves[1])?)?;
    for (account, copied) in [(&ada, vec!["one"]), (&bo, vec!["one", "two"])] {
        let downloads = open(&directory.path().join("downloads"), account);
        downloads.add(copied.iter().map(|it| song(it)).collect());
        wait(|| copied.iter().all(|it| is_done(&downloads, it)));
    }
    let (mut stage, news) = start(directory.path(), &[&ada, &bo])?;
    until(&mut stage, &news, |stage| {
        stage.browsing.is_downloaded(&named(&ada, "one"))
    })?;
    while let Ok(news) = news.recv_timeout(Duration::from_millis(200)) {
        stage.learn(news);
    }
    let of_ada = ["one", "two"].map(|song| named(&ada, song));
    assert_eq!(songs(&stage), [of_ada]);
    Ok(())
}
