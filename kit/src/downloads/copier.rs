//! Copies them on a thread of its own, one at a time.

use std::collections::{HashSet, VecDeque};
use std::fs;
use std::io;
use std::mem;
use std::path::{Path, PathBuf};
use std::sync::{Arc, PoisonError};
use std::time::{Duration, Instant};

use tracing::warn;

use super::{About, Chore, Content, Download, Shared, Stage, State};
use crate::copying::{self, Copying, Halt, Original, Part, Rests};
use crate::files;

/// What is known of one, beside its file.
const ABOUT: &str = "about.json";
/// Those that were asked for, in their order.
const ASKED: &str = "asked.json";
const TOLD_EVERY: Duration = Duration::from_secs(1);

pub(super) struct Copier<C: Content>(Arc<Shared<C>>);

enum Job<C: Content> {
    Chore(Chore<C>),
    Copy(C::Owner, Box<About<C::What>>),
}

impl<C: Content> Copier<C> {
    pub fn new(shared: Arc<Shared<C>>) -> Self {
        Self(shared)
    }

    /// Ends with the application.
    pub fn work(&self) {
        let mut rests = Rests::default();
        while let Some(job) = self.next() {
            match job {
                Job::Chore(chore) => {
                    if let Err(error) = self.do_chore(chore) {
                        warn!(%error, "what is downloaded is not kept as it is");
                    }
                }
                Job::Copy(owner, about) => {
                    let halt = self.copy(&owner, (*about).clone()).err();
                    let home = C::home(&owner).filter(|_| matches!(halt, Some(Halt::NoRoom)));
                    let is_full = home.is_some_and(|home| copying::is_full(&home));
                    self.settle(&about, halt, is_full, &mut rests);
                }
            }
            self.0.report();
        }
    }

    /// Waits for something to do. `None` once the application closes.
    fn next(&self) -> Option<Job<C>> {
        let mut state = self.0.state();
        loop {
            if let Some(chore) = state.chores.pop_front() {
                return Some(Job::Chore(chore));
            }
            if state.is_closed {
                return None;
            }
            let now = Instant::now();
            let rest = state
                .rest_until
                .and_then(|it| it.checked_duration_since(now));
            let next = state.waiting.front().filter(|_| !state.is_stopped());
            let next = next.and_then(|id| state.downloads.get(id));
            if let (Some((download, owner)), None) = (next.zip(state.owner.clone()), rest) {
                let about = Box::new(download.about.clone());
                state.current = Some(C::id(&about.what).to_owned());
                return Some(Job::Copy(owner, about));
            }
            let changed = &self.0.changed;
            state = match rest {
                Some(rest) => {
                    let waited = changed.wait_timeout(state, rest);
                    waited.unwrap_or_else(PoisonError::into_inner).0
                }
                None => changed.wait(state).unwrap_or_else(PoisonError::into_inner),
            };
        }
    }

    fn do_chore(&self, chore: Chore<C>) -> io::Result<()> {
        match chore {
            Chore::Read(owner) => {
                self.read(&owner);
                self.tidy(&owner)
            }
            Chore::Note(owner, all) => change_asked::<C>(&owner, |asked| {
                let known: HashSet<_> = asked.iter().map(|it| id::<C>(it).to_owned()).collect();
                asked.extend(all.into_iter().filter(|it| !known.contains(id::<C>(it))));
            }),
            Chore::Remove(owner, all) => self.remove(&owner, &all),
            Chore::Other(write) => write(),
        }
    }

    /// Finds the copies of an owner, as they were left.
    fn read(&self, owner: &C::Owner) {
        let mut kept = read::<C>(owner);
        let mut state = self.0.state();
        if state.owner.as_ref() != Some(owner) {
            return;
        }
        kept.retain(|it| !state.is_to_remove(owner, id::<C>(&it.about)));
        state.is_reading = false;
        if mem::take(&mut state.is_cancelled) {
            let given_up = kept.extract_if(.., |it| it.stage == Stage::Pending);
            let given_up = given_up.map(|it| id::<C>(&it.about).to_owned()).collect();
            state
                .chores
                .push_back(Chore::Remove(owner.clone(), given_up));
        }
        // Those that were asked for meanwhile come last.
        let mut waiting: VecDeque<_> = kept
            .iter()
            .filter(|it| it.stage == Stage::Pending)
            .map(|it| id::<C>(&it.about).to_owned())
            .collect();
        let known: HashSet<_> = kept
            .iter()
            .map(|it| id::<C>(&it.about).to_owned())
            .collect();
        let asked = mem::take(&mut state.waiting).into_iter();
        waiting.extend(asked.filter(|it| !known.contains(it)));
        state.waiting = waiting;
        let kept = kept.into_iter();
        let kept = kept.map(|it| (id::<C>(&it.about).to_owned(), it));
        state.downloads.extend(kept);
        state.edition += 1;
    }

    fn remove(&self, owner: &C::Owner, all: &HashSet<String>) -> io::Result<()> {
        let forget =
            || change_asked::<C>(owner, |asked| asked.retain(|it| !all.contains(id::<C>(it))));
        let forgotten = noted_around(forget, || {
            for directory in all.iter().filter_map(|id| C::place(owner, id)) {
                remove(&directory);
            }
        });
        // There may be enough now.
        self.0.state().try_for_room();
        forgotten.and(self.tidy(owner))
    }

    fn tidy(&self, owner: &C::Owner) -> io::Result<()> {
        let left = {
            let state = self.0.state();
            if state.owner.as_ref() != Some(owner) {
                return Ok(());
            }
            state.any().cloned().collect()
        };
        C::tidy(owner, left)
    }

    /// Follows the end of a copy, whole or not, on a disk that `is_full` or not.
    fn settle(&self, about: &About<C::What>, halt: Option<Halt>, is_full: bool, rests: &mut Rests) {
        let mut state = self.0.state();
        state.current = None;
        let Some(download) = state.same(about) else {
            return;
        };
        let has_progressed = mem::take(&mut download.has_progressed);
        match halt {
            None => download.stage = Stage::Done,
            Some(Halt::Gone) => download.stage = Stage::Gone,
            // The others may be smaller.
            Some(Halt::NoRoom) => download.stage = Stage::NoRoom,
            _ => {}
        }
        let is_over = download.stage != Stage::Pending;
        let id = id::<C>(about);
        if is_over {
            state.waiting.retain(|it| it != id);
            state.edition += 1;
        }
        if has_progressed || is_over {
            *rests = Rests::default();
        } else if halt.as_ref().is_some_and(Halt::is_trouble) {
            state.rest_until = Some(Instant::now() + rests.take());
            // The trouble may be with this one alone.
            state.put_last(id);
        }
        match halt {
            None | Some(Halt::Stopped) => {}
            Some(Halt::NoRoom) => {
                if is_full {
                    state.give_up_for_room();
                }
            }
            Some(Halt::Gone) => warn!("what is to be copied is gone"),
            Some(Halt::Refused) => {
                // To insist would look like an attack.
                state.is_refused = true;
                warn!("nothing more is downloaded with this account");
            }
            Some(error) => warn!(%error, "a download is to go on later"),
        }
    }

    fn copy(&self, owner: &C::Owner, about: About<C::What>) -> Result<(), Halt> {
        let directory = C::place(owner, id::<C>(&about)).ok_or(Halt::Gone)?;
        fs::create_dir_all(&directory)?;
        let whole = directory.join(C::FILE);
        let part = part_of(&whole);
        let mut going = Going {
            shared: &self.0,
            owner,
            directory,
            about,
            told: Instant::now(),
        };
        if !going.about.is_ready {
            let mut what = going.about.what.clone();
            C::gather(&going, owner, &mut what)?;
            going.about.what = what;
            going.about.is_ready = true;
            going.note()?;
        }
        copying::copy(&mut going, &part, &whole)
    }
}

/// One that is being copied.
pub struct Going<'a, C: Content> {
    shared: &'a Shared<C>,
    owner: &'a C::Owner,
    directory: PathBuf,
    about: About<C::What>,
    told: Instant,
}

impl<C: Content> Going<'_, C> {
    /// Its own.
    pub fn directory(&self) -> &Path {
        &self.directory
    }

    /// Tells of the others too.
    pub fn read<T>(&self, read: impl FnOnce(&State<C>) -> T) -> T {
        read(&self.shared.state())
    }

    /// Fails once the server is to be left alone, before it is asked for more.
    pub fn go_on(&self) -> Result<(), Halt> {
        let mut state = self.shared.state();
        let is_wanted =
            !state.is_closed && !state.is_stopped() && state.same(&self.about).is_some();
        is_wanted.then_some(()).ok_or(Halt::Stopped)
    }

    /// Changes what is told of it, unless the copy is to stop.
    fn change(&self, change: impl FnOnce(&mut Download<C::What>)) -> Result<(), Halt> {
        let mut state = self.shared.state();
        if state.is_closed || state.is_stopped() || !state.chores.is_empty() {
            return Err(Halt::Stopped);
        }
        change(state.same(&self.about).ok_or(Halt::Stopped)?);
        Ok(())
    }
}

impl<C: Content> Copying for Going<'_, C> {
    fn original(&mut self) -> &mut Original {
        &mut self.about.original
    }

    fn part(&self, start: u64, length: u64, version: Option<&str>) -> Result<Part, Halt> {
        C::part(self.owner, id::<C>(&self.about), start, length, version)
    }

    fn note(&mut self) -> Result<(), Halt> {
        self.change(|download| download.about.clone_from(&self.about))?;
        files::keep(&self.directory.join(ABOUT), &self.about)?;
        Ok(())
    }

    /// Unless the copy is to stop.
    fn tell(&mut self, received: u64, has_progressed: bool) -> Result<(), Halt> {
        self.change(|download| {
            download.has_progressed |= has_progressed;
            download.received = received;
        })?;
        if self.told.elapsed() >= TOLD_EVERY {
            self.told = Instant::now();
            self.shared.report();
        }
        Ok(())
    }
}

fn id<C: Content>(about: &About<C::What>) -> &str {
    C::id(&about.what)
}

/// Where a file is until it is whole.
fn part_of(whole: &Path) -> PathBuf {
    whole.with_added_extension("part")
}

/// The copies of an owner, those that were asked for first at the start.
fn read<C: Content>(owner: &C::Owner) -> Vec<Download<C::What>> {
    let directories = C::all(owner).map(|all| directories(&all));
    let directories = directories.unwrap_or_else(|| Ok(Vec::new()));
    let directories = directories.unwrap_or_else(|error| {
        warn!(%error, "the downloads are not read");
        Vec::new()
    });
    let mut downloads = Vec::new();
    for directory in directories {
        match read_one(&directory, C::FILE) {
            Ok(Some(download)) => downloads.push(download),
            // It was being removed.
            Ok(None) => remove(&directory),
            Err(error) => {
                warn!(%error, "a download is not read");
                // Nobody could see it any more.
                if files::is_damage(&error) {
                    remove(&directory);
                }
            }
        }
    }
    let begun: HashSet<_> = downloads
        .iter()
        .map(|it| id::<C>(&it.about).to_owned())
        .collect();
    let others = asked::<C>(owner).into_iter();
    let others = others.filter(|about| !begun.contains(id::<C>(about)));
    downloads.extend(others.map(|about| Download::new(about, Stage::Pending)));
    downloads.sort_by_key(Download::turn);
    downloads
}

fn read_one<W>(directory: &Path, file: &str) -> io::Result<Option<Download<W>>>
where
    W: serde::de::DeserializeOwned,
{
    let Some(about) = files::read(&directory.join(ABOUT))? else {
        return Ok(None);
    };
    let is_done = directory.join(file).try_exists()?;
    let stage = if is_done { Stage::Done } else { Stage::Pending };
    Ok(Some(Download::new(about, stage)))
}

/// What was asked for, and is not whole.
fn asked<C: Content>(owner: &C::Owner) -> Vec<About<C::What>> {
    let Some(home) = C::home(owner) else {
        return Vec::new();
    };
    let asked = files::read(&home.join(ASKED)).unwrap_or_else(|error| {
        warn!(%error, "some downloads are forgotten");
        None
    });
    let mut asked: Vec<About<C::What>> = asked.unwrap_or_default();
    asked.retain(|about| {
        let place = C::place(owner, id::<C>(about));
        place.is_some_and(|place| !place.join(C::FILE).exists())
    });
    asked
}

fn change_asked<C: Content>(
    owner: &C::Owner,
    change: impl FnOnce(&mut Vec<About<C::What>>),
) -> io::Result<()> {
    let Some(home) = C::home(owner) else {
        return Err(io::ErrorKind::InvalidFilename.into());
    };
    let mut asked = asked::<C>(owner);
    change(&mut asked);
    files::keep(&home.join(ASKED), &asked)
}

/// Notes something before the disk changes, so that a cut does not undo it. A full disk
/// may only take the note after.
fn noted_around(note: impl Fn() -> io::Result<()>, change: impl FnOnce()) -> io::Result<()> {
    let noted = note();
    change();
    noted.or_else(|_| note())
}

fn directories(parent: &Path) -> io::Result<Vec<PathBuf>> {
    let entries = match fs::read_dir(parent) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        entries => entries?,
    };
    let paths = entries.flatten().map(|entry| entry.path());
    Ok(paths.filter(|path| path.is_dir()).collect())
}

fn remove(directory: &Path) {
    // What would be left without it is removed another time.
    let removed = or_gone(fs::remove_file(directory.join(ABOUT)));
    let removed = removed.and_then(|()| or_gone(fs::remove_dir_all(directory)));
    if let Err(error) = removed {
        warn!(%error, "a download is not removed");
    }
}

fn or_gone(removed: io::Result<()>) -> io::Result<()> {
    match removed {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        removed => removed,
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use super::*;

    #[test]
    fn a_full_disk_is_noted_on_once_there_is_room() {
        let (is_full, attempts) = (Cell::new(true), Cell::new(0));
        let note = || {
            attempts.set(attempts.get() + 1);
            if is_full.get() {
                Err(io::ErrorKind::StorageFull.into())
            } else {
                Ok(())
            }
        };
        assert!(noted_around(note, || {}).is_err());
        attempts.set(0);
        assert!(noted_around(note, || is_full.set(false)).is_ok());
        assert_eq!(attempts.get(), 2);
        attempts.set(0);
        assert!(noted_around(note, || {}).is_ok());
        assert_eq!(attempts.get(), 1);
    }
}
