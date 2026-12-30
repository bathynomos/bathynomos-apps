//! Room for work that takes memory: what does not fit waits for the rest to be
//! done.

use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};

pub struct Room {
    taken: Mutex<Taken>,
    left: Condvar,
    most: Taken,
    /// The most bytes that one thing may take, which is for who enters to check.
    pub largest: u64,
}

#[derive(Debug, Clone, Copy, Default)]
struct Taken {
    bytes: u64,
    tasks: usize,
    /// How many wait that go before the others.
    awaited: usize,
}

/// A place in the room, until it is dropped.
pub struct Place<'a> {
    room: &'a Room,
    bytes: u64,
}

impl Room {
    pub fn new(bytes: u64, tasks: usize, largest: u64) -> Self {
        Self {
            taken: Mutex::default(),
            left: Condvar::new(),
            most: Taken {
                bytes,
                tasks,
                awaited: 0,
            },
            largest,
        }
    }

    fn lock(&self) -> MutexGuard<'_, Taken> {
        self.taken.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Waits until there is room for this many bytes. What is larger than the
    /// room has it alone.
    pub fn enter(&self, bytes: u64) -> Place<'_> {
        let is_full = |taken: &mut Taken| self.is_full(taken, bytes);
        let taken = self
            .left
            .wait_while(self.lock(), is_full)
            .unwrap_or_else(PoisonError::into_inner);
        self.take(taken, bytes)
    }

    /// The same for what may not be wanted any more once there is room: `None` then.
    /// What is awaited goes before the rest.
    pub fn enter_if(
        &self,
        bytes: u64,
        is_awaited: bool,
        is_wanted: &dyn Fn() -> bool,
    ) -> Option<Place<'_>> {
        let mut taken = self.lock();
        taken.awaited += usize::from(is_awaited);
        let lets_pass = |taken: &Taken| !is_awaited && taken.awaited > 0;
        while is_wanted() && (self.is_full(&taken, bytes) || lets_pass(&taken)) {
            taken = self
                .left
                .wait(taken)
                .unwrap_or_else(PoisonError::into_inner);
        }
        taken.awaited -= usize::from(is_awaited);
        if is_wanted() {
            return Some(self.take(taken, bytes));
        }
        drop(taken);
        // Others may have let this one pass.
        self.left.notify_all();
        None
    }

    fn is_full(&self, taken: &Taken, bytes: u64) -> bool {
        let is_alone = taken.tasks == 0;
        let fits = taken.bytes.saturating_add(bytes) <= self.most.bytes;
        !is_alone && !(fits && taken.tasks < self.most.tasks)
    }

    fn take(&self, mut taken: MutexGuard<'_, Taken>, bytes: u64) -> Place<'_> {
        taken.bytes = taken.bytes.saturating_add(bytes);
        taken.tasks += 1;
        drop(taken);
        // What let this one pass may have room as well.
        self.left.notify_all();
        Place { room: self, bytes }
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
    fn what_is_awaited_goes_first_and_what_is_passed_is_dropped() {
        let room = Room::new(10, 1, 50);
        let is_passed = AtomicBool::new(false);
        let (enters, entered) = mpsc::channel();
        thread::scope(|scope| {
            let first = room.enter(4);
            let wait = |name, is_awaited, is_wanted: fn(&AtomicBool) -> bool| {
                let (room, enters, is_passed) = (&room, enters.clone(), &is_passed);
                scope.spawn(move || {
                    let place = room.enter_if(1, is_awaited, &|| is_wanted(is_passed));
                    let _ = enters.send((name, place.is_some()));
                });
            };
            wait("next", false, |_| true);
            wait("passed", true, |is_passed| {
                !is_passed.load(Ordering::Relaxed)
            });
            wait("awaited", true, |_| true);
            while room.lock().awaited < 2 {
                thread::yield_now();
            }
            is_passed.store(true, Ordering::Relaxed);
            drop(first);
            let mut came: Vec<_> = entered.iter().take(3).collect();
            came.retain(|(_, has_entered)| *has_entered);
            assert_eq!(came, [("awaited", true), ("next", true)]);
        });
    }
}
