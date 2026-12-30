//! What the system says of the network, for what should not cost the viewer.
//!
//! Where nothing tells, it is free: only Android bills by the byte, and it does.

use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use tracing::warn;

use crate::files;

type Listener = Box<dyn Fn(bool) + Send>;

struct Network {
    is_metered: bool,
    listeners: Vec<Listener>,
}

/// Until Android tells, nothing is taken to be free.
static NETWORK: Mutex<Network> = Mutex::new(Network {
    is_metered: cfg!(target_os = "android"),
    listeners: Vec::new(),
});

/// Calls `listener` with whether the network is billed by the byte, at once and
/// then whenever it changes.
pub fn follow(listener: impl Fn(bool) + Send + 'static) {
    let mut network = NETWORK.lock().unwrap_or_else(PoisonError::into_inner);
    listener(network.is_metered);
    network.listeners.push(Box::new(listener));
}

/// Whether the network is billed by the byte.
pub fn is_metered() -> bool {
    let network = NETWORK.lock().unwrap_or_else(PoisonError::into_inner);
    network.is_metered
}

/// What the system says of the network now.
pub fn tell(is_metered: bool) {
    let mut network = NETWORK.lock().unwrap_or_else(PoisonError::into_inner);
    if network.is_metered != is_metered {
        network.is_metered = is_metered;
        for listener in &network.listeners {
            listener(is_metered);
        }
    }
}

/// Whether the downloads may use what is billed by the byte, as their owner chose.
/// They may not at first.
pub struct MobileData(PathBuf);

impl MobileData {
    /// `state` is the directory of what the application keeps.
    pub fn new(state: &Path) -> Self {
        Self(state.join("mobile-data.json"))
    }

    pub fn is_allowed(&self) -> bool {
        let kept = files::read(&self.0).unwrap_or_else(|error| {
            warn!(%error, "the downloads keep off mobile data");
            None
        });
        kept.unwrap_or_default()
    }

    pub fn allow(&self, is_allowed: bool) {
        if let Err(error) = files::keep(&self.0, &is_allowed) {
            warn!(%error, "the choice about mobile data is not kept");
        }
    }
}
