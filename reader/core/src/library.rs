//! The servers that the reader linked, and the copies of their books: one for the
//! whole process, which may copy while it has no window.

use std::collections::HashMap;
use std::io;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use bathynomos_kit::covers::Covers;
use bathynomos_kit::downloads::{Progress, Underway};
use bathynomos_kit::network::{self, MobileData};
use tracing::warn;

use crate::copier::{Copier, Step};
use crate::copies::{Copies, Store};
use crate::drive::Drives;
use crate::server::{Guest, Tunnel};
use crate::shelf::ShelfId;
use crate::shelves::Shelves;
use crate::worker::Kept;

/// Told as [`Copier::start`] says.
type Report = Box<dyn Fn(&Copies, Step) + Send>;

pub struct Library {
    pub(crate) drives: Arc<Drives>,
    shelves: Arc<Shelves>,
    mobile_data: MobileData,
    copying: Mutex<Copying>,
    report: Arc<Mutex<Option<Report>>>,
}

struct Copying {
    /// By their servers.
    copiers: HashMap<ShelfId, Copier>,
    is_metered: bool,
    allows_metered: bool,
}

impl Copying {
    fn is_held(&self) -> bool {
        self.is_metered && !self.allows_metered
    }
}

fn lock<T>(shared: &Mutex<T>) -> MutexGuard<'_, T> {
    shared.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Library {
    /// Links the servers that are kept, and goes on with the copies.
    pub fn open(
        kept: &Kept,
        store: Store,
        covers: Option<Arc<Covers>>,
        tunnel: Option<Arc<dyn Tunnel>>,
        guest: Option<Arc<dyn Guest>>,
        drives: Arc<Drives>,
    ) -> io::Result<Arc<Self>> {
        let shelves = Shelves::new(Arc::clone(&drives), store, kept.read()?);
        let shelves = Arc::new(shelves.keeping(covers).through(tunnel).with(guest));
        let servers = kept.servers();
        for server in servers.all() {
            shelves.link(&server.account)?;
        }
        if servers.are_all()
            && let Err(error) = shelves.forget_others()
        {
            warn!(%error, "books that nobody can read are left on this device");
        }
        let mobile_data = kept.mobile_data();
        let library = Arc::new(Self {
            drives,
            shelves,
            copying: Mutex::new(Copying {
                copiers: HashMap::new(),
                is_metered: false,
                allows_metered: mobile_data.is_allowed(),
            }),
            mobile_data,
            report: Arc::default(),
        });
        let followed = Arc::downgrade(&library);
        network::follow(move |is_metered| {
            if let Some(library) = followed.upgrade() {
                library.meet_network(is_metered);
            }
        });
        for server in library.shelves.servers() {
            library.join(server)?;
        }
        Ok(library)
    }

    pub fn shelves(&self) -> &Arc<Shelves> {
        &self.shelves
    }

    /// Calls `report` from now on, as [`Copier::start`] says.
    pub fn watch(&self, report: impl Fn(&Copies, Step) + Send + 'static) {
        *lock(&self.report) = Some(Box::new(report));
    }

    /// Starts to copy from a server.
    pub(crate) fn join(&self, server: ShelfId) -> io::Result<()> {
        let mut copying = lock(&self.copying);
        if let Some((from, copies)) = self.shelves.copied(server) {
            copies.hold(copying.is_held());
            let report = Arc::clone(&self.report);
            let tell = move |copies: &Copies, step| {
                if let Some(report) = &*lock(&report) {
                    report(copies, step);
                }
            };
            let copier = Copier::start(from, copies, Box::new(tell))?;
            copying.copiers.insert(server, copier);
        }
        Ok(())
    }

    pub(crate) fn leave(&self, server: ShelfId) {
        lock(&self.copying).copiers.remove(&server);
    }

    /// Other books of this server are to be copied, or fewer.
    pub fn wake(&self, server: ShelfId) {
        self.shelves.stop_idle(server);
        if let Some(copier) = lock(&self.copying).copiers.get(&server) {
            copier.wake();
        }
    }

    /// The device has a network again: the copies go on now, and not at their next try.
    pub fn reconnect(&self) {
        self.change(|_| {});
    }

    /// What is billed by the byte is left alone, unless the reader allows it.
    pub fn meet_network(&self, is_metered: bool) {
        self.change(|copying| copying.is_metered = is_metered);
    }

    pub fn allows_mobile_data(&self) -> bool {
        lock(&self.copying).allows_metered
    }

    pub fn allow_mobile_data(&self, is_allowed: bool) {
        self.mobile_data.allow(is_allowed);
        self.change(|copying| copying.allows_metered = is_allowed);
    }

    fn change(&self, change: impl FnOnce(&mut Copying)) {
        let mut copying = lock(&self.copying);
        change(&mut copying);
        for (server, copier) in &copying.copiers {
            if let Some(copies) = self.shelves.copies(*server) {
                copies.hold(copying.is_held());
                self.shelves.stop_idle(*server);
                copier.wake();
                self.tell(&copies, Step::UnderWay);
            }
        }
    }

    fn tell(&self, copies: &Copies, step: Step) {
        if let Some(report) = &*lock(&self.report) {
            report(copies, step);
        }
    }

    fn all(&self) -> impl Iterator<Item = (ShelfId, Arc<Copies>)> {
        let servers = self.shelves.servers().into_iter();
        servers.filter_map(|server| Some((server, self.shelves.copies(server)?)))
    }

    /// What is being copied, for who shows it outside the application, with the title
    /// of its series. `None` when there is nothing left to copy, or no room for it.
    pub fn underway(&self) -> Option<Underway> {
        let all: Vec<Underway> = self.all().filter_map(|(_, it)| it.underway()).collect();
        let left = all.iter().map(|it| it.left).sum();
        let mut all = all.into_iter();
        let first = all.next()?;
        let is_copied = |it: &Underway| matches!(it.progress, Progress::Copying(_));
        let shown = if is_copied(&first) {
            first
        } else {
            all.find(is_copied).unwrap_or(first)
        };
        Some(Underway { left, ..shown })
    }

    /// Gives up all the books that are not whole, but for those that are paused.
    pub fn cancel(&self) {
        for (server, copies) in self.all() {
            if let Err(error) = copies.give_up() {
                warn!(%error, "what was given up will be copied");
            }
            self.wake(server);
            self.tell(&copies, Step::Book);
        }
    }
}
