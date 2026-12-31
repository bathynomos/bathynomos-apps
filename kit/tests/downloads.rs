//! What is copied, and in which order, from a server that gives one byte at a time.

use std::collections::HashSet;
use std::io::{self, Read};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use bathynomos_kit::copying::{Halt, Part};
use bathynomos_kit::downloads::{Content, Downloads, Going};
use serde::{Deserialize, Serialize};

const PATIENCE: Duration = Duration::from_secs(20);
const SIZE: u64 = 300;

#[derive(Default)]
struct Server {
    /// The names of what was asked for, each once.
    asked: Vec<String>,
    /// How many bytes it may still give.
    let_out: u64,
}

#[derive(Clone)]
struct Owner {
    directory: PathBuf,
    server: Arc<Mutex<Server>>,
}

impl PartialEq for Owner {
    fn eq(&self, other: &Self) -> bool {
        self.directory == other.directory
    }
}

fn lock(server: &Mutex<Server>) -> MutexGuard<'_, Server> {
    server.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Waits to be let out.
struct Slow {
    server: Arc<Mutex<Server>>,
    left: u64,
}

impl Read for Slow {
    fn read(&mut self, into: &mut [u8]) -> io::Result<usize> {
        if self.left == 0 {
            return Ok(0);
        }
        let start = Instant::now();
        while lock(&self.server).let_out == 0 {
            if start.elapsed() > PATIENCE {
                return Err(io::ErrorKind::TimedOut.into());
            }
            thread::sleep(Duration::from_millis(1));
        }
        lock(&self.server).let_out -= 1;
        self.left -= 1;
        into[0] = b'a';
        Ok(1)
    }
}

/// What is remembered of a file.
#[derive(Clone, Serialize, Deserialize)]
struct Named {
    id: String,
}

struct Files;

impl Content for Files {
    type What = Named;
    type Owner = Owner;

    const FILE: &'static str = "file";

    fn id(what: &Named) -> &str {
        &what.id
    }

    fn home(owner: &Owner) -> Option<PathBuf> {
        Some(owner.directory.clone())
    }

    fn all(owner: &Owner) -> Option<PathBuf> {
        Some(owner.directory.join("all"))
    }

    fn place(owner: &Owner, id: &str) -> Option<PathBuf> {
        Some(owner.directory.join("all").join(id))
    }

    fn gather(_: &Going<'_, Self>, _: &Owner, _: &mut Named) -> Result<(), Halt> {
        Ok(())
    }

    fn part(owner: &Owner, id: &str, start: u64, _: u64, _: Option<&str>) -> Result<Part, Halt> {
        lock(&owner.server).asked.push(id.to_owned());
        Ok(Part {
            start,
            size: SIZE,
            version: None,
            content: Box::new(Slow {
                server: Arc::clone(&owner.server),
                left: SIZE - start,
            }),
        })
    }
}

fn open(owner: &Owner) -> io::Result<Downloads<Files>> {
    let downloads = Downloads::new(|| {})?;
    downloads.be(Some(owner.clone()));
    Ok(downloads)
}

fn add(downloads: &Downloads<Files>, files: &[&str]) {
    let files = files.iter().map(|id| Named {
        id: (*id).to_owned(),
    });
    downloads.add(files);
}

fn queue(downloads: &Downloads<Files>) -> Vec<String> {
    let copies = downloads.copies();
    copies.read(|state| state.queue().map(|it| it.id.clone()).collect())
}

fn wait(is_there: impl Fn() -> bool) {
    let start = Instant::now();
    while !is_there() {
        assert!(start.elapsed() < PATIENCE, "nothing comes");
        thread::sleep(Duration::from_millis(2));
    }
}

#[test]
fn files_are_copied_in_the_order_of_their_owner_but_for_the_paused_ones() -> io::Result<()> {
    let directory = tempfile::tempdir()?;
    let owner = Owner {
        directory: directory.path().to_owned(),
        server: Arc::default(),
    };
    let asked = || lock(&owner.server).asked.clone();
    let set = |files: &[&str]| files.iter().map(|it| (*it).to_owned()).collect();
    let downloads = open(&owner)?;
    add(&downloads, &["a", "b", "c", "d"]);
    wait(|| asked() == ["a"]);
    downloads.put_first(vec!["d".to_owned(), "b".to_owned()]);
    assert_eq!(queue(&downloads), ["d", "b", "a", "c"]);
    downloads.pause(set(&["a", "b"]), true);
    // The one that is under way stops with the next byte.
    lock(&owner.server).let_out = 1;
    wait(|| asked() == ["a", "d"]);
    // The next one is given no byte before this is closed.
    downloads.be(None);
    lock(&owner.server).let_out = 1;
    drop(downloads);

    let downloads = open(&owner)?;
    wait(|| asked() == ["a", "d", "d"]);
    assert_eq!(queue(&downloads), ["d", "b", "a", "c"]);
    lock(&owner.server).let_out = 10_000;
    wait(|| queue(&downloads) == ["b", "a"]);
    let is_paused = |id| downloads.copies().read(|state| state.is_paused(id));
    assert!(is_paused("a") && is_paused("b"));
    assert_eq!(
        downloads.copies().read(|state| state.underway(|it| &it.id)),
        None
    );
    downloads.pause(set(&["a", "b"]), false);
    wait(|| queue(&downloads).is_empty());
    assert_eq!(asked(), ["a", "d", "d", "c", "b", "a"]);
    Ok(())
}

#[test]
fn one_that_has_begun_to_come_is_whole_before_those_put_first() -> io::Result<()> {
    let directory = tempfile::tempdir()?;
    let owner = Owner {
        directory: directory.path().to_owned(),
        server: Arc::default(),
    };
    let downloads = open(&owner)?;
    add(&downloads, &["a", "b", "c"]);
    lock(&owner.server).let_out = 10;
    wait(|| lock(&owner.server).let_out == 0);
    let part = directory.path().join("all/a/file.part");
    wait(|| part.metadata().is_ok_and(|it| it.len() == 10));
    downloads.put_first(vec!["c".to_owned()]);
    assert_eq!(queue(&downloads), ["a", "c", "b"]);
    lock(&owner.server).let_out = 10_000;
    wait(|| queue(&downloads).is_empty());
    let mut asked = lock(&owner.server).asked.clone();
    // It may be asked for what is left of it.
    asked.dedup();
    assert_eq!(asked, ["a", "c", "b"]);
    Ok(())
}

#[test]
fn what_is_chosen_before_the_copies_are_read_counts() -> io::Result<()> {
    let directory = tempfile::tempdir()?;
    let owner = Owner {
        directory: directory.path().to_owned(),
        server: Arc::default(),
    };
    let asked = serde_json::json!(["a", "b", "c"].map(|id| serde_json::json!({
        "id": id,
        "asked": "2026-01-01T00:00:00Z",
        "rank": 0,
        "size": null,
        "version": null,
        "is_ready": false,
    })));
    std::fs::write(directory.path().join("asked.json"), asked.to_string())?;
    lock(&owner.server).let_out = 10_000;
    let downloads = Downloads::<Files>::new(|| {})?;
    downloads.hold(true);
    downloads.be(Some(owner.clone()));
    downloads.pause(HashSet::from(["a".to_owned()]), true);
    downloads.put_first(vec!["c".to_owned()]);
    downloads.hold(false);
    wait(|| queue(&downloads) == ["a"]);
    assert!(!lock(&owner.server).asked.contains(&"a".to_owned()));
    Ok(())
}
