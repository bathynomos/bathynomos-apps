//! Plays songs to a file, and listens to it.

mod common;

use std::error::Error;
use std::fs;
use std::io::{self, Cursor, Read};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::{Duration, Instant};

use bathynomos_audio::playback::{Order, Playback};
use bathynomos_audio::player::{self, Player, Report};
use bathynomos_audio::queue::{Queue, Repeat};
use bathynomos_audio::track::Location;
use bathynomos_audio_core::library::{Clue, Song};
use bathynomos_audio_core::lyrics::Lyrics;
use bathynomos_audio_core::server::{self, Moment, Playlist, Row, Server};
use bathynomos_kit::copying::Part;
use bathynomos_kit::http;
use common::make;

type Outcome = Result<(), Box<dyn Error>>;

const PATIENCE: Duration = Duration::from_secs(20);
const SOON: Duration = Duration::from_secs(5);
/// The size, in bytes, of the start of a WAV file.
const HEADER: usize = 44;

/// Plays into the file `output`, as fast as it can.
fn player(output: &Path) -> Result<(Player, Receiver<Report>), Box<dyn Error>> {
    let (report, reports) = mpsc::channel();
    let output = output.to_string_lossy();
    let options = [
        ("ao", "pcm"),
        ("ao-pcm-file", &*output),
        ("ao-pcm-waveheader", "no"),
        ("audio-format", "s16"),
    ];
    let player = Player::new(&options, move |it| {
        // The test may have ended.
        let _ = report.send(it);
    })?;
    Ok((player, reports))
}

fn at(address: &str) -> Location {
    Location::Address(address.to_owned())
}

/// What happened until the music ended, but for the time that went by.
fn until_the_end(reports: &Receiver<Report>) -> Result<Vec<Report>, Box<dyn Error>> {
    let mut all = Vec::new();
    loop {
        match reports.recv_timeout(PATIENCE)? {
            Report::Reached(..) => {}
            end @ Report::Ended(_) => {
                all.push(end);
                return Ok(all);
            }
            report => all.push(report),
        }
    }
}

/// Cuts one sound in two songs, as an album recorded in one take.
fn one_take(directory: &Path) -> Result<(Vec<u8>, [PathBuf; 2]), Box<dyn Error>> {
    let whole = directory.join("whole.wav");
    let sound = "-f lavfi -i sine=f=333:r=44100:d=2 -ac 2 -bitexact -map_metadata -1";
    make(sound, &["-c:a", "pcm_s16le"], &whole)?;
    let halves = [directory.join("1.flac"), directory.join("2.flac")];
    let input = whole.to_string_lossy().into_owned();
    let cuts = ["atrim=end_sample=40000", "atrim=start_sample=40000"];
    for (half, cut) in halves.iter().zip(cuts) {
        make("-i", &[&input, "-af", cut], half)?;
    }
    Ok((fs::read(whole)?.split_off(HEADER), halves))
}

#[test]
fn nothing_is_heard_between_two_songs() -> Outcome {
    let directory = tempfile::tempdir()?;
    let (whole, halves) = one_take(directory.path())?;
    let heard = directory.path().join("heard");
    let (player, reports) = player(&heard)?;
    let [first, second] = halves.each_ref().map(|it| it.to_string_lossy());
    player.obey(Order::Pause)?;
    player.obey(Order::Open(at(&first), 1, 0.0))?;
    player.obey(Order::FollowWith(Some((at(&second), 2))))?;
    player.obey(Order::Play)?;
    let expected = [Report::Started(1), Report::Started(2), Report::Ended(2)];
    assert_eq!(until_the_end(&reports)?, expected);
    drop(player);
    let heard = fs::read(heard)?;
    assert_eq!(heard.len(), whole.len());
    assert!(heard == whole, "the sound is not the one that was cut");
    Ok(())
}

#[test]
fn a_song_that_does_not_play_is_told() -> Outcome {
    let directory = tempfile::tempdir()?;
    let (_, [song, _]) = one_take(directory.path())?;
    let (player, reports) = player(&directory.path().join("heard"))?;
    player.obey(Order::Pause)?;
    player.obey(Order::Open(at(&song.to_string_lossy()), 1, 0.0))?;
    player.obey(Order::FollowWith(Some((at("/nowhere.flac"), 2))))?;
    player.obey(Order::Play)?;
    let expected = [
        Report::Started(1),
        Report::Started(2),
        Report::Failed(2),
        Report::Ended(2),
    ];
    assert_eq!(until_the_end(&reports)?, expected);
    Ok(())
}

#[test]
fn a_song_that_is_cut_before_its_end_is_told() -> Outcome {
    let directory = tempfile::tempdir()?;
    let (_, [_, next]) = one_take(directory.path())?;
    let song = directory.path().join("long.flac");
    make("-f lavfi -i sine=d=20", &[], &song)?;
    let file = fs::read(&song)?;
    fs::write(&song, &file[..file.len() / 2])?;
    let (player, reports) = player(&directory.path().join("heard"))?;
    player.obey(Order::Pause)?;
    player.obey(Order::Open(at(&song.to_string_lossy()), 1, 0.0))?;
    player.obey(Order::FollowWith(Some((at(&next.to_string_lossy()), 2))))?;
    player.obey(Order::Play)?;
    let expected = [
        Report::Started(1),
        Report::Failed(1),
        Report::Started(2),
        Report::Ended(2),
    ];
    assert_eq!(until_the_end(&reports)?, expected);
    Ok(())
}

#[test]
fn what_follows_can_change_while_a_song_plays() -> Outcome {
    let directory = tempfile::tempdir()?;
    let (_, halves) = one_take(directory.path())?;
    let [first, second] = halves.each_ref().map(|it| it.to_string_lossy());
    let (player, reports) = player(&directory.path().join("heard"))?;
    player.obey(Order::Pause)?;
    player.obey(Order::Open(at(&first), 1, 0.0))?;
    player.obey(Order::FollowWith(Some((at(&second), 2))))?;
    player.obey(Order::FollowWith(Some((at(&first), 3))))?;
    player.obey(Order::Play)?;
    let expected = [Report::Started(1), Report::Started(3), Report::Ended(3)];
    assert_eq!(until_the_end(&reports)?, expected);
    Ok(())
}

fn obey(player: &Player, orders: Vec<Order<&str>>) -> Result<(), player::Error> {
    orders
        .into_iter()
        .try_for_each(|order| player.obey(order.map(at)))
}

/// Plays these songs until the music stops, and gives the one it stopped on, if
/// that one played.
fn listen(songs: &[&str], repeat: Repeat) -> Result<Option<String>, Box<dyn Error>> {
    let directory = tempfile::tempdir()?;
    let (player, reports) = player(&directory.path().join("heard"))?;
    let mut playback = Playback::default();
    obey(&player, playback.repeat(repeat))?;
    obey(&player, playback.play(Queue::new(songs.to_vec(), 0)))?;
    let mut last = None;
    while playback.is_playing() {
        let report = reports.recv_timeout(PATIENCE)?;
        obey(&player, playback.take(report))?;
        match report {
            Report::Started(_) => last = playback.queue().current().map(|&it| it.to_owned()),
            Report::Failed(_) => last = None,
            Report::Reached(..) | Report::Ended(_) => {}
        }
    }
    Ok(last)
}

#[test]
fn the_music_goes_past_the_songs_that_do_not_play() -> Outcome {
    let directory = tempfile::tempdir()?;
    let (_, halves) = one_take(directory.path())?;
    let [first, last] = halves.each_ref().map(|it| it.to_string_lossy());
    let gone = "/nowhere.flac";
    for songs in [
        &[&*first, gone, &last][..],
        &[gone, gone, &last],
        &[&first, gone, gone, &last],
    ] {
        assert_eq!(listen(songs, Repeat::Off)?.as_deref(), Some(&*last));
    }
    Ok(())
}

#[test]
fn the_music_stops_when_no_song_plays_any_more() -> Outcome {
    for repeat in [Repeat::Off, Repeat::All, Repeat::One] {
        assert_eq!(listen(&["/nowhere.flac"; 3], repeat)?, None);
    }
    Ok(())
}

#[test]
fn a_song_can_start_again_while_it_opens() -> Outcome {
    let directory = tempfile::tempdir()?;
    let (_, [song, _]) = one_take(directory.path())?;
    let (player, reports) = player(&directory.path().join("heard"))?;
    player.obey(Order::Open(at(&song.to_string_lossy()), 1, 0.0))?;
    player.obey(Order::Seek(0.0))?;
    assert_eq!(until_the_end(&reports)?.last(), Some(&Report::Ended(1)));
    Ok(())
}

#[test]
fn the_end_is_told_however_fast_a_song_fails() -> Outcome {
    let directory = tempfile::tempdir()?;
    let (player, reports) = player(&directory.path().join("heard"))?;
    for ticket in 0..2000 {
        player.obey(Order::Open(at("/nowhere.flac"), ticket, 0.0))?;
        assert_eq!(
            until_the_end(&reports)?.last(),
            Some(&Report::Ended(ticket))
        );
    }
    Ok(())
}

#[test]
fn a_song_goes_to_a_place_chosen_as_it_opens() -> Outcome {
    let directory = tempfile::tempdir()?;
    let (whole, _) = one_take(directory.path())?;
    let song = directory.path().join("whole.wav");
    let song = song.to_string_lossy();
    let heard = directory.path().join("heard");
    let (player, reports) = player(&heard)?;
    let mut playback = Playback::default();
    // This player is faster than any sound card: it only plays once it is there.
    player.obey(Order::Pause)?;
    let mut orders = playback.play(Queue::new(vec![&*song], 0));
    orders.retain(|order| *order != Order::Play);
    orders.extend(playback.toggle());
    orders.extend(playback.seek(1.5));
    obey(&player, orders)?;
    loop {
        let report = reports.recv_timeout(PATIENCE)?;
        obey(&player, playback.take(report))?;
        if matches!(report, Report::Reached(_, position) if position >= 1.5) {
            break;
        }
    }
    obey(&player, playback.toggle())?;
    while playback.is_playing() {
        obey(&player, playback.take(reports.recv_timeout(PATIENCE)?))?;
    }
    drop(player);
    let heard = fs::read(heard)?;
    assert!(whole.ends_with(&heard), "another part of the song is heard");
    // The place can fall between two samples, of four bytes.
    assert!(heard.len().abs_diff(whole.len() / 4) <= 4);
    Ok(())
}

#[test]
fn a_song_starts_from_a_place_and_the_next_one_from_its_beginning() -> Outcome {
    let directory = tempfile::tempdir()?;
    let (whole, halves) = one_take(directory.path())?;
    let heard = directory.path().join("heard");
    let (player, reports) = player(&heard)?;
    let [first, second] = halves.each_ref().map(|it| it.to_string_lossy());
    player.obey(Order::Pause)?;
    player.obey(Order::Open(at(&first), 1, 0.5))?;
    player.obey(Order::FollowWith(Some((at(&second), 2))))?;
    player.obey(Order::Play)?;
    until_the_end(&reports)?;
    drop(player);
    let left = 2 * whole.len() / 4 * 3 / 2;
    let heard = fs::read(heard)?;
    assert!(
        heard.len().abs_diff(left) < whole.len() / 100,
        "{}",
        heard.len()
    );
    assert!(whole.ends_with(&heard));
    Ok(())
}

#[test]
fn a_faster_song_is_shorter() -> Outcome {
    let directory = tempfile::tempdir()?;
    let (whole, [first, _]) = one_take(directory.path())?;
    let song = first.with_file_name("whole.wav");
    let heard = directory.path().join("heard");
    let (player, reports) = player(&heard)?;
    player.obey(Order::Speed(2.0))?;
    player.obey(Order::Open(at(&song.to_string_lossy()), 1, 0.0))?;
    until_the_end(&reports)?;
    drop(player);
    let heard = fs::read(heard)?;
    assert!(
        heard.len().abs_diff(whole.len() / 2) < whole.len() / 10,
        "{}",
        heard.len()
    );
    Ok(())
}

/// Gives its only file in parts, and is lost now and then.
struct Parts {
    file: Vec<u8>,
    asked: AtomicU32,
}

/// The connection is cut there.
struct Cut;

impl Read for Cut {
    fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
        Err(io::ErrorKind::ConnectionReset.into())
    }
}

impl Server for Parts {
    fn songs(&self) -> server::Result<Vec<Song>> {
        Ok(Vec::new())
    }

    fn row(&self, _: Row) -> server::Result<Vec<Clue>> {
        Ok(Vec::new())
    }

    fn playlists(&self) -> server::Result<Vec<Playlist>> {
        Ok(Vec::new())
    }

    fn playlist(&self, _: &str) -> server::Result<Vec<Song>> {
        Ok(Vec::new())
    }

    fn list(&self) -> server::Result<Vec<Song>> {
        Ok(Vec::new())
    }

    fn put_in_list(&self, _: &str, _: bool) -> server::Result<()> {
        Ok(())
    }

    fn lyrics(&self, _: &str) -> server::Result<Option<Lyrics>> {
        Ok(None)
    }

    fn cover(&self, _: &str, _: u32) -> server::Result<Option<Vec<u8>>> {
        Ok(None)
    }

    fn tell_of(&self, _: &str, _: Moment) -> server::Result<()> {
        Ok(())
    }

    fn address_of(&self, _: &str) -> Option<String> {
        None
    }

    fn part(&self, song: &str, start: u64, length: u64, _: Option<&str>) -> server::Result<Part> {
        match song {
            "song" => {}
            "silent" => thread::sleep(3 * SOON),
            _ => return Err(http::Error::Missing.into()),
        }
        let size = self.file.len();
        let from = usize::try_from(start).unwrap_or(size).min(size);
        let count = usize::try_from(length).unwrap_or(size).min(size - from);
        let content = self.file[from..from + count].to_vec();
        let content: Box<dyn Read + Send> = match self.asked.fetch_add(1, Ordering::Relaxed) {
            0 => return Err(http::Error::Starting.into()),
            1 => Box::new(Cursor::new(content).take(100_000).chain(Cut)),
            _ => Box::new(Cursor::new(content)),
        };
        Ok(Part {
            start,
            size: size as u64,
            version: None,
            content,
        })
    }
}

#[test]
fn a_file_that_a_server_gives_in_parts_plays_whole_and_from_a_place() -> Outcome {
    let directory = tempfile::tempdir()?;
    let song = directory.path().join("long.wav");
    let sound = "-f lavfi -i sine=r=44100:d=40 -ac 2 -bitexact -map_metadata -1";
    make(sound, &["-c:a", "pcm_s16le"], &song)?;
    let file = fs::read(&song)?;
    let sound = file[HEADER..].to_vec();
    let server: Arc<dyn Server> = Arc::new(Parts {
        file,
        asked: AtomicU32::new(0),
    });
    let of_server = |song: &str| Location::Server(Arc::clone(&server), song.to_owned());
    for (start, left) in [(0.0, sound.len()), (30.0, sound.len() / 4)] {
        let heard = directory.path().join("heard");
        let (player, reports) = player(&heard)?;
        player.obey(Order::Pause)?;
        player.obey(Order::Open(of_server("song"), 1, start))?;
        player.obey(Order::FollowWith(Some((of_server("another"), 2))))?;
        player.obey(Order::Play)?;
        until_the_end(&reports)?;
        drop(player);
        let heard = fs::read(heard)?;
        // In samples of two channels: one more may be heard before the place.
        assert!(heard.len().abs_diff(left) <= 4);
        assert!(sound.ends_with(&heard));
    }
    Ok(())
}

#[test]
fn a_server_that_does_not_answer_holds_nothing_back() -> Outcome {
    let directory = tempfile::tempdir()?;
    let song = directory.path().join("song.wav");
    make("-f lavfi -i sine=d=1", &[], &song)?;
    let server: Arc<dyn Server> = Arc::new(Parts {
        file: Vec::new(),
        asked: AtomicU32::new(0),
    });
    let silent = || Location::Server(Arc::clone(&server), "silent".to_owned());
    let (player, reports) = player(&directory.path().join("heard"))?;
    player.obey(Order::Open(silent(), 1, 0.0))?;
    thread::sleep(SOON / 10);
    let since = Instant::now();
    player.obey(Order::Open(at(&song.to_string_lossy()), 2, 0.0))?;
    until_the_end(&reports)?;
    player.obey(Order::Open(silent(), 3, 0.0))?;
    thread::sleep(SOON / 10);
    drop(player);
    assert!(since.elapsed() < SOON);
    Ok(())
}
