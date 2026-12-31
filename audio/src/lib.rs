//! bathynomos-audio: the player's audiobooks and music, from a drive or a server at home, with a
//! controller.

pub mod app;
pub mod books;
pub mod bridge;
pub mod browsing;
pub mod covers;
pub mod downloads;
pub mod drive;
pub mod hearing;
pub mod held;
pub mod kept;
pub mod library;
pub mod linking;
pub mod listening;
pub mod lyrics;
pub mod marks;
pub mod names;
pub mod options;
pub mod playback;
pub mod player;
pub mod playing;
pub mod queue;
pub mod records;
pub mod search;
pub mod server;
pub mod session;
pub mod sources;
pub mod stage;
pub mod tags;
pub mod teller;
pub mod track;
#[cfg(target_os = "android")]
pub mod transfers;
