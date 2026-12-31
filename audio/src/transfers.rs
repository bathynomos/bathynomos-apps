//! The downloads as Android shows them, and keeps them going.

use std::sync::Arc;

use bathynomos_audio_core::downloads::{self, Downloads};
use bathynomos_audio_core::server::keys::{KEYS, Keyring};
use bathynomos_kit::downloads::Underway;
use bathynomos_kit::files;
use bathynomos_kit_ui::transfers::{self, Transfers};
use tracing::error;

use crate::covers::WIDEST;

struct Songs(Arc<Downloads>);

impl Transfers for Songs {
    fn underway(&self) -> Option<Underway> {
        self.0.underway()
    }

    fn cancel(&self) {
        self.0.cancel();
    }
}

/// Goes on with the downloads, in a process that may have no window.
pub fn prepare() {
    let (state, data) = (
        files::state("bathynomos-audio"),
        files::data("bathynomos-audio"),
    );
    let (Some(state), Some(data)) = (state, data) else {
        error!("there is no home directory");
        return;
    };
    let keys = Keyring::new(state.join(KEYS));
    let downloads = downloads::of_process(&state, data, WIDEST, keys);
    transfers::provide(Songs(downloads));
}
