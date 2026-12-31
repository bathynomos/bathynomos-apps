//! What Reader does, whatever shows it: the books, where they come from, and
//! what the reader does with them.

mod ahead;
pub mod archive;
mod attention;
pub mod backed;
pub mod copier;
pub mod copies;
pub mod drive;
pub mod files;
pub mod gallery;
mod greys;
mod jump;
pub mod library;
pub mod marks;
pub mod novel;
pub mod picture;
pub mod reading;
pub mod retry;
pub mod room;
pub mod server;
pub mod session;
pub mod shelf;
pub mod shelves;
pub mod spread;
pub mod state;
mod way;
pub mod worker;

/// What the books are called.
pub use bathynomos_book_files::naming;

/// That of Reader, which the servers are told.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
