//! What an application copies from its server to the device, one at a time, to have
//! it without the server.
//!
//! Each has a directory of its own. It is copied a part at a time, so that a copy
//! goes on where it was after the server, the network or the application has gone
//! away.

mod copier;

use std::collections::{HashMap, HashSet, VecDeque};
use std::io;
use std::mem;
use std::path::PathBuf;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Instant;

use jiff::Timestamp;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::copying::{Halt, Original, Part};
use crate::network;
use crate::worker::Worker;
use copier::Copier;
pub use copier::Going;

/// What the copies are of, which the application knows.
pub trait Content: Send + Sync + Sized + 'static {
    /// One of them, as it is remembered beside its file.
    type What: Clone + Send + Serialize + DeserializeOwned + 'static;
    /// Whose copies they are, and what it takes to ask their server.
    type Owner: Clone + PartialEq + Send + 'static;

    /// The name of the file, once it is whole.
    const FILE: &'static str;

    /// The name that the server gives it.
    fn id(what: &Self::What) -> &str;

    /// Where the list of what is asked for is; `None` when the owner has no proper name.
    fn home(owner: &Self::Owner) -> Option<PathBuf>;

    /// Holds a directory for each.
    fn all(owner: &Self::Owner) -> Option<PathBuf>;

    /// In [`Self::all`]; `None` when it has no proper name.
    fn place(owner: &Self::Owner, id: &str) -> Option<PathBuf>;

    /// Reads all that goes with the file, and says in `what` what there is.
    fn gather(
        going: &Going<'_, Self>,
        owner: &Self::Owner,
        what: &mut Self::What,
    ) -> Result<(), Halt>;

    /// A part of the file, as in [`Part::request`].
    fn part(
        owner: &Self::Owner,
        id: &str,
        start: u64,
        length: u64,
        version: Option<&str>,
    ) -> Result<Part, Halt>;

    /// Removes what several share, once none of these has it.
    fn tidy(_owner: &Self::Owner, _left: Vec<Self::What>) -> io::Result<()> {
        Ok(())
    }
}

/// What is known of one that is copied.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct About<W> {
    #[serde(flatten)]
    what: W,
    asked: Timestamp,
    /// Among those that were asked for with it.
    rank: usize,
    #[serde(flatten)]
    original: Original,
    /// All but the file is here.
    is_ready: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Progress {
    /// For its turn, or for the server.
    Waiting,
    /// For a network that its owner lets it use.
    WaitingForWifi,
    /// The part that is here, from 0 to 1.
    Copying(f64),
    Done,
    /// The device has no room for it.
    NoRoom,
    /// The server does not let this account copy it.
    Refused,
    /// The server has it no more.
    Gone,
    /// It cannot be read, or not whole.
    Failed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Stage {
    Pending,
    Done,
    /// Until some room may have been made.
    NoRoom,
    Gone,
}

#[derive(Debug)]
struct Download<W> {
    about: About<W>,
    stage: Stage,
    /// Its owner has it wait until they say otherwise.
    is_paused: bool,
    /// In bytes.
    received: u64,
    /// Since the copy last started.
    has_progressed: bool,
}

impl<W> Download<W> {
    fn new(about: About<W>, stage: Stage) -> Self {
        Self {
            about,
            stage,
            is_paused: false,
            received: 0,
            has_progressed: false,
        }
    }

    fn turn(&self) -> (Timestamp, usize) {
        (self.about.asked, self.about.rank)
    }
}

/// The next to be whole, for who shows it outside the application.
#[derive(Debug, Clone, PartialEq)]
pub struct Underway {
    /// `None` while what was asked before is read.
    pub name: Option<String>,
    pub progress: Progress,
    /// Those that are not whole, this one included.
    pub left: usize,
}

/// Something to do on the disk, before anything else is copied.
enum Chore<C: Content> {
    /// Finds the copies of this owner.
    Read(C::Owner),
    /// Remembers these.
    Note(C::Owner, Vec<About<C::What>>),
    /// Remembers that these come before the others, in this order.
    PutFirst(C::Owner, Vec<String>),
    /// Remembers that these are paused, or not any more.
    Pause(C::Owner, HashSet<String>, bool),
    /// Removes the files of these.
    Remove(C::Owner, HashSet<String>),
    Other(Box<dyn FnOnce() -> io::Result<()> + Send>),
}

/// What is here, and what is still to come.
pub struct State<C: Content> {
    /// Whose copies these are.
    owner: Option<C::Owner>,
    /// By their names on the server.
    downloads: HashMap<String, Download<C::What>>,
    /// Those that are still to be copied, the next one first.
    waiting: VecDeque<String>,
    /// In their order.
    chores: VecDeque<Chore<C>>,
    /// What was asked before is not known yet.
    is_reading: bool,
    /// What it turns out to be is to be given up.
    is_cancelled: bool,
    /// The one that is being copied.
    current: Option<String>,
    /// The server is left to what plays.
    is_held: bool,
    /// The network is billed by what goes through it.
    is_metered: bool,
    allows_metered: bool,
    /// The server does not let this account in: nothing is copied until another takes
    /// its place.
    is_refused: bool,
    /// The last attempt failed: the next one is not before.
    rest_until: Option<Instant>,
    /// Grows each time that others are whole.
    edition: u64,
    is_closed: bool,
}

impl<C: Content> Default for State<C> {
    fn default() -> Self {
        Self {
            owner: None,
            downloads: HashMap::new(),
            waiting: VecDeque::new(),
            chores: VecDeque::new(),
            is_reading: false,
            is_cancelled: false,
            current: None,
            is_held: false,
            is_metered: false,
            allows_metered: false,
            is_refused: false,
            rest_until: None,
            edition: 0,
            is_closed: false,
        }
    }
}

type Report = Box<dyn Fn() + Send + Sync>;

struct Shared<C: Content> {
    state: Mutex<State<C>>,
    /// There may be something to do.
    changed: Condvar,
    report: Mutex<Option<Report>>,
}

impl<C: Content> Default for Shared<C> {
    fn default() -> Self {
        Self {
            state: Mutex::default(),
            changed: Condvar::new(),
            report: Mutex::default(),
        }
    }
}

impl<C: Content> Shared<C> {
    fn state(&self) -> MutexGuard<'_, State<C>> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Changes the state, and wakes the copier.
    fn change(&self, change: impl FnOnce(&mut State<C>)) {
        change(&mut self.state());
        self.changed.notify_all();
    }

    fn report(&self) {
        let report = self.report.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(report) = &*report {
            report();
        }
    }
}

/// What is here, for all those who play it or show it.
pub struct Copies<C: Content>(Arc<Shared<C>>);

impl<C: Content> Clone for Copies<C> {
    fn clone(&self) -> Self {
        Self(Arc::clone(&self.0))
    }
}

impl<C: Content> Default for Copies<C> {
    fn default() -> Self {
        Self(Arc::default())
    }
}

impl<C: Content> Copies<C> {
    /// The copier waits meanwhile.
    pub fn read<T>(&self, read: impl FnOnce(&State<C>) -> T) -> T {
        read(&self.0.state())
    }

    /// Has this done on the disk, after what was asked for before.
    pub fn write(&self, write: impl FnOnce() -> io::Result<()> + Send + 'static) {
        let chore = Chore::Other(Box::new(write));
        self.0.change(|state| state.chores.push_back(chore));
    }
}

pub struct Downloads<C: Content> {
    copies: Copies<C>,
    /// Alone to change what is on the disk. Dropped, it waits for the chores.
    _copier: Worker,
}

impl<C: Content> Downloads<C> {
    /// Calls `report`, from another thread, when what is told here has changed.
    pub fn new(report: impl Fn() + Send + Sync + 'static) -> io::Result<Self> {
        let copies = Copies::default();
        let copier = Copier::new(Arc::clone(&copies.0));
        let worker = Worker::new("copier")?;
        worker.run(move || copier.work());
        let downloads = Self {
            copies,
            _copier: worker,
        };
        downloads.watch(report);
        Ok(downloads)
    }

    pub fn copies(&self) -> &Copies<C> {
        &self.copies
    }

    fn change(&self, change: impl FnOnce(&mut State<C>)) {
        self.copies.0.change(change);
    }

    /// Calls `report` instead from now on, and once at first.
    pub fn watch(&self, report: impl Fn() + Send + Sync + 'static) {
        let shared = &self.copies.0;
        *shared.report.lock().unwrap_or_else(PoisonError::into_inner) = Some(Box::new(report));
        shared.report();
    }

    /// Has these downloads know when the system changes network.
    pub fn follow_network(self: &Arc<Self>) {
        let followed = Arc::downgrade(self);
        network::follow(move |is_metered| {
            if let Some(downloads) = followed.upgrade() {
                downloads.meet_network(is_metered);
            }
        });
    }

    /// Tells of the copies of this owner, once they are read, and goes on with those
    /// that are not whole.
    pub fn be(&self, owner: Option<C::Owner>) {
        self.change(|state| {
            // Those of the same owner are known, and one may be under way.
            if owner.is_some() && state.owner == owner && !state.is_refused {
                return;
            }
            state.downloads.clear();
            state.waiting.clear();
            state.is_refused = false;
            state.is_cancelled = false;
            state.is_reading = owner.is_some();
            state.rest_until = None;
            state.edition += 1;
            state.chores.extend(owner.clone().map(Chore::Read));
            state.owner = owner;
        });
    }

    /// Copies these, in this order.
    pub fn add(&self, all: impl IntoIterator<Item = C::What>) {
        let asked = Timestamp::now();
        self.change(|state| {
            let Some(owner) = state.owner.clone() else {
                return;
            };
            let mut added = Vec::new();
            for (rank, what) in all.into_iter().enumerate() {
                let id = C::id(&what).to_owned();
                if state.downloads.contains_key(&id) {
                    continue;
                }
                let about = About {
                    what,
                    asked,
                    rank,
                    original: Original::default(),
                    is_ready: false,
                };
                added.push(about.clone());
                state.waiting.push_back(id.clone());
                let download = Download::new(about, Stage::Pending);
                state.downloads.insert(id, download);
            }
            // Its owner may have made some room, or know that the server is back.
            state.try_for_room();
            state.rest_until = None;
            state.chores.push_back(Chore::Note(owner, added));
        });
    }

    pub fn remove(&self, all: HashSet<String>) {
        self.change(|state| {
            state.downloads.retain(|id, _| !all.contains(id));
            state.waiting.retain(|id| !all.contains(id));
            state.edition += 1;
            let owner = state.owner.clone();
            let chore = owner.map(|owner| Chore::Remove(owner, all));
            state.chores.extend(chore);
        });
    }

    /// Has these wait until they are to go on, wherever they are.
    pub fn pause(&self, all: HashSet<String>, is_paused: bool) {
        self.change(|state| {
            state.pause(&all, is_paused);
            // Its owner may know that the server is back.
            if !is_paused {
                state.rest_until = None;
            }
            let owner = state.owner.clone();
            let chore = owner.map(|owner| Chore::Pause(owner, all, is_paused));
            state.chores.extend(chore);
        });
    }

    /// Copies these before the others, in this order, once the one that has begun to come
    /// is whole.
    pub fn put_first(&self, order: Vec<String>) {
        self.change(|state| {
            let begun = state.due().next().filter(|it| it.received > 0);
            let begun = begun.map(|it| C::id(&it.about.what).to_owned());
            let others = order.into_iter().filter(|id| begun.as_ref() != Some(id));
            let order: Vec<_> = begun.iter().cloned().chain(others).collect();
            state.put_first(&order);
            let owner = state.owner.clone();
            let chore = owner.map(|owner| Chore::PutFirst(owner, order));
            state.chores.extend(chore);
        });
    }

    /// Gives up all those that are not whole, but for what the server has no more.
    pub fn cancel(&self) {
        let pending = {
            let mut state = self.copies.0.state();
            state.is_cancelled = state.is_reading;
            state.unfinished().map(ToOwned::to_owned).collect()
        };
        self.remove(pending);
    }

    /// Nothing is copied while the server gives something to play.
    pub fn hold(&self, is_held: bool) {
        self.change(|state| state.is_held = is_held);
    }

    /// What is billed by the byte is left alone, unless the owner allows it.
    pub fn meet_network(&self, is_metered: bool) {
        self.change(|state| {
            state.is_metered = is_metered;
            state.rest_until = None;
        });
        self.copies.0.report();
    }

    pub fn allow_metered(&self, is_allowed: bool) {
        self.change(|state| state.allows_metered = is_allowed);
        self.copies.0.report();
    }

    /// The server is back.
    pub fn resume(&self) {
        self.change(|state| state.rest_until = None);
    }
}

impl<C: Content> Drop for Downloads<C> {
    fn drop(&mut self) {
        self.change(|state| state.is_closed = true);
    }
}

impl<C: Content> State<C> {
    pub fn owner(&self) -> Option<&C::Owner> {
        self.owner.as_ref()
    }

    pub fn progress(&self, id: &str) -> Option<Progress> {
        self.downloads.get(id).map(|it| self.progress_of(it))
    }

    /// In bytes, once it is known.
    pub fn size(&self, id: &str) -> Option<u64> {
        self.downloads.get(id)?.about.original.size
    }

    pub fn is_whole(&self, id: &str) -> bool {
        let download = self.downloads.get(id);
        download.is_some_and(|it| it.stage == Stage::Done)
    }

    pub fn is_paused(&self, id: &str) -> bool {
        self.downloads.get(id).is_some_and(|it| it.is_paused)
    }

    /// Those that are still to be copied, the paused ones too, in their order.
    pub fn queue(&self) -> impl Iterator<Item = &C::What> {
        let queue = self.waiting.iter().filter_map(|id| self.downloads.get(id));
        queue.map(|it| &it.about.what)
    }

    fn pause(&mut self, all: &HashSet<String>, is_paused: bool) {
        for id in all {
            if let Some(download) = self.downloads.get_mut(id) {
                download.is_paused = is_paused;
            }
        }
    }

    fn put_first(&mut self, order: &[String]) {
        let places = places(order);
        let place = |id: &String| places.get(&**id).copied().unwrap_or(places.len());
        self.waiting.make_contiguous().sort_by_key(place);
    }

    /// Those that are to be copied now, in their order.
    fn due(&self) -> impl Iterator<Item = &Download<C::What>> {
        let queue = self.waiting.iter().filter_map(|id| self.downloads.get(id));
        queue.filter(|it| !it.is_paused)
    }

    /// All of them, in no order.
    pub fn any(&self) -> impl Iterator<Item = &C::What> {
        self.downloads.values().map(|it| &it.about.what)
    }

    /// All of them, in the order in which they were asked for.
    pub fn all(&self) -> impl Iterator<Item = &C::What> {
        self.sorted(|_| true)
    }

    /// Those that are whole, in the order in which they were asked for.
    pub fn whole(&self) -> impl Iterator<Item = &C::What> {
        self.sorted(|it| it.stage == Stage::Done)
    }

    fn sorted(
        &self,
        is_told: impl Fn(&Download<C::What>) -> bool,
    ) -> impl Iterator<Item = &C::What> {
        let mut all: Vec<_> = self.downloads.values().filter(|it| is_told(it)).collect();
        all.sort_by_key(|it| it.turn());
        all.into_iter().map(|it| &it.about.what)
    }

    /// When it was asked for, and its rank among those that were asked for with it.
    pub fn turn(&self, id: &str) -> Option<(Timestamp, usize)> {
        self.downloads.get(id).map(Download::turn)
    }

    /// How far these are, together; `None` unless all were asked for.
    pub fn progress_together<'a>(
        &self,
        ids: impl IntoIterator<Item = &'a str>,
    ) -> Option<Progress> {
        let (mut count, mut here) = (0.0, 0.0);
        let (mut is_whole, mut is_pending, mut lacks_room) = (true, false, false);
        for id in ids {
            let download = self.downloads.get(id)?;
            count += 1.0;
            here += self.part_of(download);
            is_whole &= download.stage == Stage::Done;
            is_pending |= download.stage == Stage::Pending;
            lacks_room |= download.stage == Stage::NoRoom;
        }
        Some(match () {
            () if count == 0.0 => return None,
            () if is_whole => Progress::Done,
            () if !is_pending && lacks_room => Progress::NoRoom,
            () if !is_pending => Progress::Gone,
            () if self.is_refused => Progress::Refused,
            () if self.is_waiting_for_wifi() => Progress::WaitingForWifi,
            () if here == 0.0 => Progress::Waiting,
            () => Progress::Copying(here / count),
        })
    }

    /// `None` when there is nothing left to copy, or nothing that can be.
    pub fn underway(&self, name: impl FnOnce(&C::What) -> &str) -> Option<Underway> {
        // Another may have been put first since this one was asked for.
        let is_current = |it: &&Download<C::What>| self.is_current(it);
        let next = self.due().find(is_current).or_else(|| self.due().next());
        let is_over = next.is_none() && !self.is_reading;
        if is_over || self.is_refused {
            return None;
        }
        Some(Underway {
            progress: next.map_or(Progress::Waiting, |it| self.progress_of(it)),
            name: next.map(|it| name(&it.about.what).to_owned()),
            left: self.due().count(),
        })
    }

    /// Changes each time that [`Self::whole`] does.
    pub fn edition(&self) -> u64 {
        self.edition
    }

    fn progress_of(&self, download: &Download<C::What>) -> Progress {
        match download.stage {
            Stage::Done => Progress::Done,
            Stage::Gone => Progress::Gone,
            Stage::NoRoom => Progress::NoRoom,
            Stage::Pending if self.is_refused => Progress::Refused,
            Stage::Pending if self.is_waiting_for_wifi() => Progress::WaitingForWifi,
            Stage::Pending if self.is_current(download) => {
                Progress::Copying(self.part_of(download))
            }
            Stage::Pending => Progress::Waiting,
        }
    }

    /// Whether it is the one that is being copied, and its size is known.
    fn is_current(&self, download: &Download<C::What>) -> bool {
        let is_it = self.current.as_deref() == Some(C::id(&download.about.what));
        is_it && download.about.original.size.is_some()
    }

    /// How much of it is here, from 0 to 1.
    fn part_of(&self, download: &Download<C::What>) -> f64 {
        match (download.stage, download.about.original.size) {
            (Stage::Done, _) => 1.0,
            (Stage::Pending, Some(size)) if self.is_current(download) => {
                download.received as f64 / size.max(1) as f64
            }
            _ => 0.0,
        }
    }

    fn is_waiting_for_wifi(&self) -> bool {
        self.is_metered && !self.allows_metered
    }

    /// Whether the server is not to be asked for anything to copy.
    fn is_stopped(&self) -> bool {
        self.is_held || self.is_refused || self.is_waiting_for_wifi()
    }

    /// The one that a copy is for: it may have been asked for again since.
    fn same(&mut self, about: &About<C::What>) -> Option<&mut Download<C::What>> {
        let download = self.downloads.get_mut(C::id(&about.what))?;
        Some(download).filter(|it| it.about.asked == about.asked)
    }

    fn is_to_remove(&self, owner: &C::Owner, id: &str) -> bool {
        self.chores
            .iter()
            .any(|chore| matches!(chore, Chore::Remove(of, all) if of == owner && all.contains(id)))
    }

    fn unfinished(&self) -> impl Iterator<Item = &str> {
        let all = self.downloads.iter();
        let unfinished = all.filter(|(_, it)| matches!(it.stage, Stage::Pending | Stage::NoRoom));
        unfinished.map(|(id, _)| &**id)
    }

    /// Has those that lacked room tried again, after the others.
    fn try_for_room(&mut self) {
        let mut tried = Vec::new();
        for (id, download) in &mut self.downloads {
            if download.stage == Stage::NoRoom {
                download.stage = Stage::Pending;
                tried.push((download.turn(), id.clone()));
            }
        }
        tried.sort();
        self.waiting.extend(tried.into_iter().map(|(_, id)| id));
    }

    /// No other is tried: each would ask the server for nothing.
    fn give_up_for_room(&mut self) {
        for id in mem::take(&mut self.waiting) {
            if let Some(download) = self.downloads.get_mut(&id) {
                download.stage = Stage::NoRoom;
            }
        }
    }

    fn put_last(&mut self, id: &str) {
        self.waiting.retain(|it| it != id);
        self.waiting.push_back(id.to_owned());
    }
}

/// Where each is in this order.
fn places(order: &[String]) -> HashMap<&str, usize> {
    let places = order.iter().enumerate();
    places.map(|(place, id)| (&**id, place)).collect()
}
