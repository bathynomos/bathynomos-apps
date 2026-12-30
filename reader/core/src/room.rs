//! Room for work that takes memory: what does not fit waits for the rest to be
//! done.

use std::collections::BTreeMap;
use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

pub struct Room {
    taken: Mutex<Taken>,
    left: Condvar,
    /// How many bytes and tasks there is room for.
    most: (u64, usize),
    /// The most bytes that one thing may take, which is for who enters to check.
    pub largest: u64,
}

#[derive(Debug, Default)]
struct Taken {
    bytes: u64,
    tasks: usize,
    /// The ranks of those that wait in turn.
    waiting: BTreeMap<u64, usize>,
    next_turn: u64,
}

/// A place in the room, until it is dropped.
pub struct Place<'a> {
    room: &'a Room,
    bytes: u64,
    /// How long it was awaited.
    pub waited: Duration,
}

impl Room {
    pub fn new(bytes: u64, tasks: usize, largest: u64) -> Self {
        Self {
            taken: Mutex::default(),
            left: Condvar::new(),
            most: (bytes, tasks),
            largest,
        }
    }

    fn lock(&self) -> MutexGuard<'_, Taken> {
        self.taken.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Waits until there is room for this many bytes. What is larger than the
    /// room has it alone.
    pub fn enter(&self, bytes: u64) -> Place<'_> {
        let started = Instant::now();
        let is_full = |taken: &mut Taken| self.is_full(taken, bytes);
        let taken = self
            .left
            .wait_while(self.lock(), is_full)
            .unwrap_or_else(PoisonError::into_inner);
        self.take(taken, bytes, started)
    }

    /// The same for what waits with others: the lowest `rank` enters first. It may
    /// change meanwhile, which [`Self::rank_again`] tells. `None` once there is no rank
    /// any more: nobody wants it.
    pub fn enter_in_turn(&self, bytes: u64, rank: &dyn Fn() -> Option<usize>) -> Option<Place<'_>> {
        let started = Instant::now();
        let mut taken = self.lock();
        let turn = taken.next_turn;
        taken.next_turn += 1;
        loop {
            let now = rank();
            let before = match now {
                Some(now) => taken.waiting.insert(turn, now),
                None => taken.waiting.remove(&turn),
            };
            let is_first = taken.waiting.values().min() == now.as_ref();
            if now.is_some() && is_first && !self.is_full(&taken, bytes) {
                taken.waiting.remove(&turn);
                return Some(self.take(taken, bytes, started));
            }
            // Another may be the first now.
            if before != now {
                self.left.notify_all();
            }
            now?;
            taken = self
                .left
                .wait(taken)
                .unwrap_or_else(PoisonError::into_inner);
        }
    }

    /// Those that wait are to look at their ranks again.
    pub fn rank_again(&self) {
        let _taken = self.lock();
        self.left.notify_all();
    }

    /// The ranks of those that wait in turn, by when they came.
    #[cfg(test)]
    pub fn waiting(&self) -> BTreeMap<u64, usize> {
        self.lock().waiting.clone()
    }

    fn is_full(&self, taken: &Taken, bytes: u64) -> bool {
        let is_alone = taken.tasks == 0;
        let fits = taken.bytes.saturating_add(bytes) <= self.most.0;
        !is_alone && !(fits && taken.tasks < self.most.1)
    }

    fn take(&self, mut taken: MutexGuard<'_, Taken>, bytes: u64, started: Instant) -> Place<'_> {
        taken.bytes = taken.bytes.saturating_add(bytes);
        taken.tasks += 1;
        drop(taken);
        // What let this one pass may have room as well.
        self.left.notify_all();
        Place {
            room: self,
            bytes,
            waited: started.elapsed(),
        }
    }
}

impl Drop for Place<'_> {
    fn drop(&mut self) {
        let mut taken = self.room.lock();
        taken.bytes -= self.bytes;
        taken.tasks -= 1;
        drop(taken);
        self.room.left.notify_all();
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::mpsc::{self, TryRecvError};
    use std::thread;

    use super::*;

    #[test]
    fn what_does_not_fit_waits() {
        let room = Room::new(10, 2, 50);
        let (enters, entered) = mpsc::channel();
        thread::scope(|scope| {
            let first = room.enter(4);
            let second = room.enter(4);
            for bytes in [1, 50] {
                let (room, enters) = (&room, enters.clone());
                scope.spawn(move || {
                    let place = room.enter(bytes);
                    // Whoever hears it finds the room as it says.
                    let _ = enters.send((bytes, room.lock().tasks));
                    drop(place);
                });
            }
            // Two are there, whatever they take.
            assert_eq!(entered.try_recv(), Err(TryRecvError::Empty));
            drop(first);
            assert_eq!(entered.recv(), Ok((1, 2)));
            assert_eq!(entered.try_recv(), Err(TryRecvError::Empty));
            drop(second);
            assert_eq!(entered.recv(), Ok((50, 1)));
        });
    }

    #[test]
    fn the_lowest_rank_goes_first_whatever_it_was_and_what_has_none_leaves() {
        let room = Room::new(10, 1, 50);
        let is_turned = AtomicBool::new(false);
        let (enters, entered) = mpsc::channel();
        thread::scope(|scope| {
            let first = room.enter(4);
            for (name, before, after) in [
                ("left", Some(0), None),
                ("last", Some(1), Some(20)),
                ("next", Some(2), Some(10)),
                ("seen", Some(3), Some(0)),
            ] {
                let (room, enters, is_turned) = (&room, enters.clone(), &is_turned);
                scope.spawn(move || {
                    let rank = || {
                        let is_turned = is_turned.load(Ordering::Relaxed);
                        if is_turned { after } else { before }
                    };
                    let place = room.enter_in_turn(1, &rank);
                    let _ = enters.send((name, place.is_some()));
                });
            }
            while room.waiting().len() < 4 {
                thread::yield_now();
            }
            is_turned.store(true, Ordering::Relaxed);
            room.rank_again();
            assert_eq!(entered.recv(), Ok(("left", false)));
            let ranks = || room.waiting().values().sum::<usize>();
            while ranks() != 30 {
                thread::yield_now();
            }
            drop(first);
            let came: Vec<_> = entered.iter().take(3).collect();
            assert_eq!(came, [("seen", true), ("next", true), ("last", true)]);
        });
    }
}
