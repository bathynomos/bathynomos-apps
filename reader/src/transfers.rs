//! The downloads as Android shows them, and keeps them going.

use std::sync::Arc;

use bathynomos_kit::downloads::Underway;
use bathynomos_kit_ui::transfers::{self, Transfers};
use bathynomos_reader_core::library::Library;
use tracing::error;

use crate::app;

struct Books(Arc<Library>);

impl Transfers for Books {
    fn underway(&self) -> Option<Underway> {
        self.0.underway()
    }

    fn cancel(&self) {
        self.0.cancel();
    }
}

/// Goes on with the downloads, in a process that may have no window.
pub fn prepare() {
    match app::library() {
        Ok(library) => transfers::provide(Books(library)),
        Err(error) => error!("nothing can be downloaded: {error:#}"),
    }
}

/// Tells Android when there is something to copy. It is told again each time, as it
/// may have refused, or stopped what it had started.
pub fn keep_going(library: &Library) {
    if library.underway().is_some() {
        transfers::keep(library.allows_mobile_data());
    }
}
