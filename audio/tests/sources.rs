//! Follows the drives and the servers together.

#[path = "../../kit/tests/server/mod.rs"]
mod server;

use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use bathynomos_audio::sources::{Kept, Place, Sources, ToRead, Told};
use bathynomos_audio_core::downloads::Copies;
use bathynomos_audio_core::server::Trouble;
use bathynomos_audio_core::server::account::{Account, Password, find, sign_in};
use bathynomos_audio_core::server::feeds::Feeds;
use bathynomos_audio_core::server::keys::Keyring;
use bathynomos_kit::http;
use bathynomos_kit::servers::Account as _;
use serde_json::{Value, json};

use server::{Request, serve};

type Outcome = Result<(), Box<dyn std::error::Error>>;

const PATIENCE: Duration = Duration::from_secs(10);
const SHORTLY: Duration = Duration::from_millis(20);

fn told(status: &str, name: &str, content: Value) -> Value {
    json!({ "subsonic-response": { "status": status, "type": "navidrome", name: content } })
}

/// A server that gives this song, unless `code` tells that it fails.
fn account(
    song: &'static str,
    code: impl Fn(&Request) -> Option<u32> + Send + 'static,
) -> Result<Account, Box<dyn std::error::Error>> {
    let address = serve(move |request| {
        let is_listing = request.path == "/rest/search3";
        if is_listing && let Some(code) = code(request) {
            let error = json!({ "code": code, "message": "No" });
            return (200, told("failed", "error", error));
        }
        let songs = if is_listing && request.query.contains("songOffset=0") {
            json!([{ "id": song, "title": song }])
        } else {
            json!([])
        };
        let (name, content) = match &*request.path {
            "/rest/getStarred2" => ("starred2", json!({})),
            "/rest/getPlaylists" => (
                "playlists",
                json!({ "playlist": [{ "id": "night", "name": "Night" }] }),
            ),
            "/rest/getPlaylist" if song == "listed" => (
                "playlist",
                json!({ "entry": [{ "id": song, "title": song }] }),
            ),
            "/rest/getPlaylist" => ("playlist", json!({})),
            _ => ("searchResult3", json!({ "song": songs })),
        };
        (200, told("ok", name, content))
    })?;
    Ok(sign_in(
        &find(&address, &http::agent())?,
        "Ada",
        &Password("secret".to_owned()),
        &http::agent(),
    )?)
}

fn to_read(account: Account) -> ToRead {
    ToRead {
        account,
        listed: Vec::new(),
    }
}

fn open(accounts: impl IntoIterator<Item = Account>) -> std::io::Result<(Sources, Receiver<Told>)> {
    let (tell, news) = mpsc::channel();
    let tell = Mutex::new(tell);
    let tell = move |told| {
        let tell = tell.lock().unwrap_or_else(PoisonError::into_inner);
        // The test may have ended.
        let _ = tell.send(told);
    };
    let nowhere = Place::Directories(Vec::new());
    let sources = Sources::open(
        nowhere,
        accounts.into_iter().map(to_read).collect(),
        Vec::new(),
        Kept {
            copies: Copies::default(),
            keys: Keyring::default(),
            feeds: Arc::new(Feeds::open(PathBuf::new())),
            covers: None,
        },
        SHORTLY,
        Arc::new(tell),
    )?;
    Ok((sources, news))
}

/// Waits for these songs, once nothing else is awaited. Gives the troubles that were
/// told before.
fn until(news: &Receiver<Told>, songs: &[&str]) -> Result<Vec<Trouble>, mpsc::RecvTimeoutError> {
    let mut troubles = Vec::new();
    loop {
        match news.recv_timeout(PATIENCE)? {
            Told::Server(_, trouble) => troubles.extend(trouble),
            Told::Records {
                records,
                awaits_server: false,
            } => {
                let all = records.all();
                let titles = all.iter().map(|it| &*it.song().title);
                if titles.eq(songs.iter().copied()) {
                    return Ok(troubles);
                }
            }
            Told::Records { .. } | Told::Drives { .. } => {}
        }
    }
}

#[test]
fn a_server_that_failed_is_asked_again() -> Outcome {
    let asked = AtomicU32::new(0);
    let fails_once = move |_: &Request| (asked.fetch_add(1, Ordering::Relaxed) == 0).then_some(0);
    let (_sources, news) = open([account("low", fails_once)?])?;
    assert_eq!(until(&news, &["low"])?, [Trouble::Failed]);
    Ok(())
}

#[test]
fn the_playlists_come_after_the_songs() -> Outcome {
    let (_sources, news) = open([account("listed", |_| None)?])?;
    until(&news, &["listed"])?;
    let Told::Records { records, .. } = news.recv_timeout(PATIENCE)? else {
        return Err("no playlists".into());
    };
    let titles = records.playlists().iter().map(|it| it.title.as_deref());
    assert_eq!(titles.collect::<Vec<_>>(), [Some("Night")]);
    Ok(())
}

#[test]
fn the_list_has_what_the_server_is_still_to_be_told() -> Outcome {
    let (sources, news) = open([])?;
    until(&news, &[])?;
    let account = account("listed", |_| None)?;
    let owner = account.owner();
    let song = format!("{owner}/listed");
    let listed = vec![(song.clone(), true)];
    sources.read(ToRead { account, listed });
    until(&news, &["listed"])?;
    let titles = || match news.recv_timeout(PATIENCE) {
        Ok(Told::Records { records, .. }) => {
            let playlists = records.playlists().iter();
            Some(playlists.map(|it| it.title.clone()).collect::<Vec<_>>())
        }
        _ => None,
    };
    let night = Some("Night".to_owned());
    assert_eq!(titles(), Some(vec![None, night.clone()]));
    sources.put_in_list(owner, vec![song.clone()], false);
    assert_eq!(titles(), Some(vec![night.clone()]));
    // What is kept here is in the same list.
    sources.show_list(vec![song]);
    assert_eq!(titles(), Some(vec![None, night]));
    Ok(())
}

#[test]
fn a_server_that_refuses_the_listener_is_left_alone() -> Outcome {
    let asked = Arc::new(AtomicU32::new(0));
    let count = Arc::clone(&asked);
    let refuses = move |_: &Request| {
        count.fetch_add(1, Ordering::Relaxed);
        Some(40)
    };
    let (_sources, news) = open([account("low", refuses)?])?;
    assert_eq!(until(&news, &[])?, [Trouble::Refused]);
    assert!(news.recv_timeout(10 * SHORTLY).is_err());
    assert_eq!(asked.load(Ordering::Relaxed), 1);
    Ok(())
}

#[test]
fn a_server_that_is_stuck_does_not_delay_another() -> Outcome {
    let (go_on, stuck) = mpsc::channel::<()>();
    let (reach, reached) = mpsc::channel();
    let waits = move |_: &Request| {
        let _ = reach.send(());
        // Until the end of the test.
        let _ = stuck.recv();
        None
    };
    let (old, new) = (account("old", waits)?, account("new", |_| None)?);
    let owners = [old.owner(), new.owner()];
    let (sources, news) = open([old])?;
    reached.recv_timeout(PATIENCE)?;
    sources.read(to_read(new));
    loop {
        if let Told::Records { records, .. } = news.recv_timeout(PATIENCE)?
            && records.all().len() == 1
        {
            break;
        }
    }
    let [old, new] = owners;
    sources.leave(old);
    until(&news, &["new"])?;
    drop(go_on);
    assert!(news.recv_timeout(10 * SHORTLY).is_err());
    sources.leave(new);
    until(&news, &[])?;
    Ok(())
}

#[test]
fn two_servers_may_call_two_songs_the_same() -> Outcome {
    let servers = [account("low", |_| None)?, account("low", |_| None)?];
    let (_sources, news) = open(servers)?;
    until(&news, &["low", "low"])?;
    Ok(())
}
