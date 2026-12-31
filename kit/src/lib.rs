//! What the applications of BathynomOS have in common.
//!
//! Nothing here knows what an application is for: that belongs to the crate of
//! each.

pub mod activity;
pub mod address;
pub mod bathynomos;
pub mod choices;
pub mod copying;
pub mod covers;
pub mod downloads;
pub mod files;
pub mod fling;
pub mod grid;
pub mod http;
pub mod item;
pub mod jellyfin;
pub mod letter_pad;
pub mod memo;
pub mod menu;
#[cfg(any(target_os = "linux", target_os = "android", windows))]
pub mod mounts;
pub mod network;
pub mod news;
pub mod notes;
pub mod owed;
pub mod pictures;
pub mod readers;
pub mod releases;
pub mod rows;
pub mod servers;
pub mod shelf;
pub mod words;
pub mod worker;
