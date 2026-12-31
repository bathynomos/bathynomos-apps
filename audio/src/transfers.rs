//! The downloads as Android shows them, and keeps them going.

use std::sync::Arc;

use bathynomos_kit::downloads::Underway;
use bathynomos_kit::files;
use bathynomos_kit_ui::transfers::{self, Transfers};
use tracing::error;

use crate::downloads::{self, Downloads};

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
    match downloads::of_process(&state, data) {
        Ok(downloads) => transfers::provide(Songs(downloads)),
        Err(error) => error!(%error, "nothing can be downloaded"),
    }
}
