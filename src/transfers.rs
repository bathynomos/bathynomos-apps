//! The downloads as Android shows them, and keeps them going.

use std::sync::Arc;

use bathynomos_kit::downloads::Underway;
use bathynomos_kit_ui::transfers::{self, Transfers};
use tracing::error;

use crate::directories::Directories;
use crate::downloads::{self, Downloads};

struct Films(Arc<Downloads>);

impl Transfers for Films {
    fn underway(&self) -> Option<Underway> {
        self.0.underway()
    }

    fn cancel(&self) {
        self.0.cancel();
    }
}

/// Goes on with the downloads, in a process that may have no window.
pub fn prepare() {
    let Some(kept_in) = Directories::of_the_user() else {
        error!("there is no home directory");
        return;
    };
    match downloads::of_process(&kept_in) {
        Ok(downloads) => transfers::provide(Films(downloads)),
        Err(error) => error!(%error, "nothing can be downloaded"),
    }
}
