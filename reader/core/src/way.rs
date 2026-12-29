//! The copies of a server give way to the pages that are read from it: on a slow
//! network, each would make the other late.

use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

/// The pages that come next are asked for one after the other.
const CLEAR_AFTER: Duration = Duration::from_millis(500);

#[derive(Default)]
pub struct Way {
    traffic: Mutex<Traffic>,
    less: Condvar,
}

#[derive(Default)]
struct Traffic {
    pages: usize,
    /// When the last one was there.
    last: Option<Instant>,
}

/// A page is on its way until this is gone.
pub struct Coming<'a>(&'a Way);

impl Way {
    fn lock(&self) -> MutexGuard<'_, Traffic> {
        self.traffic.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn take(&self) -> Coming<'_> {
        self.lock().pages += 1;
        Coming(self)
    }

    /// Waits until no page is on its way, for as long as this. False when one still
    /// is.
    pub fn is_clear_within(&self, patience: Duration) -> bool {
        let end = Instant::now() + patience;
        let mut traffic = self.lock();
        loop {
            let now = Instant::now();
            let clear = match traffic.last {
                _ if traffic.pages > 0 => None,
                None => Some(now),
                Some(last) => Some(last + CLEAR_AFTER),
            };
            if clear.is_some_and(|clear| clear <= now) {
                return true;
            }
            if now >= end {
                return false;
            }
            let next = clear.map_or(end, |clear| clear.min(end));
            let waited = self.less.wait_timeout(traffic, next - now);
            (traffic, _) = waited.unwrap_or_else(PoisonError::into_inner);
        }
    }
}

impl Drop for Coming<'_> {
    fn drop(&mut self) {
        let mut traffic = self.0.lock();
        traffic.pages -= 1;
        traffic.last = Some(Instant::now());
        drop(traffic);
        self.0.less.notify_all();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_way_is_clear_a_while_after_the_last_page() {
        let way = Way::default();
        assert!(way.is_clear_within(Duration::ZERO));
        let coming = way.take();
        assert!(!way.is_clear_within(Duration::from_millis(20)));
        drop(coming);
        assert!(!way.is_clear_within(Duration::ZERO));
        assert!(way.is_clear_within(2 * CLEAR_AFTER));
    }
}
