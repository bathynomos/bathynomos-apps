//! What the screen of a real device does under a finger, noted line after line for
//! `Measure.java`, which asks for it: see `docs/measuring.md`.

#![allow(unsafe_code)]

use std::fmt::{Arguments, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, PoisonError};

use crate::touch::clock;

#[cxx::bridge(namespace = "bathynomos::kit")]
pub(crate) mod ffi {
    // SAFETY: declared with the header that defines it. It is for the thread of the
    // interface, whose QML calls it.
    unsafe extern "C++" {
        include!("bathynomos-kit-ui/measure_android.h");
        fn measure();
    }

    extern "Rust" {
        #[cxx_name = "openNotes"]
        fn open();
        #[cxx_name = "closeNotes"]
        fn close() -> String;
        #[cxx_name = "takesNotes"]
        fn is_open() -> bool;
        #[cxx_name = "takeNote"]
        fn take(line: &str);
    }
}

// The C++ asks EGL when each picture was shown.
#[link(name = "EGL")]
unsafe extern "C" {}

static IS_OPEN: AtomicBool = AtomicBool::new(false);
static NOTES: Mutex<String> = Mutex::new(String::new());

fn open() {
    NOTES.lock().unwrap_or_else(PoisonError::into_inner).clear();
    IS_OPEN.store(true, Ordering::Relaxed);
}

fn close() -> String {
    IS_OPEN.store(false, Ordering::Relaxed);
    std::mem::take(&mut NOTES.lock().unwrap_or_else(PoisonError::into_inner))
}

fn is_open() -> bool {
    IS_OPEN.load(Ordering::Relaxed)
}

fn take(line: &str) {
    note(format_args!("{line}"));
}

/// A line, after the time when it is told, in milliseconds. From any thread.
pub(crate) fn note(line: Arguments<'_>) {
    if !is_open() {
        return;
    }
    let told = clock().as_secs_f64() * 1000.0;
    let mut notes = NOTES.lock().unwrap_or_else(PoisonError::into_inner);
    // A string takes all that it is given.
    let _ = writeln!(notes, "{told:.2} {line}");
}
