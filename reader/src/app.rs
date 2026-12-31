//! The program: puts the parts together, and runs until the reader leaves.

use std::ffi::OsString;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};

use anyhow::{Context, anyhow};
use bathynomos_design::text_entry::Arrangement;
#[cfg(not(target_os = "android"))]
use bathynomos_kit::bathynomos;
#[cfg(target_os = "android")]
use bathynomos_kit_ui::android;
use bathynomos_kit_ui::keyboard::BUTTONS;
use bathynomos_kit_ui::language::{choose, languages, speak};
use bathynomos_kit_ui::updates::{self, Application};
use bathynomos_reader_core::copies::Store;
use bathynomos_reader_core::drive::Drives;
use bathynomos_reader_core::files;
use bathynomos_reader_core::library::Library;
use bathynomos_reader_core::novel::text::Text;
use bathynomos_reader_core::session::Session;
use bathynomos_reader_core::state::{DRIVES, Preferences};
use bathynomos_reader_core::worker::Kept;
use clap::Parser;
use cxx_qt_lib::QGuiApplication;
use tracing::{error, info};
use tracing_subscriber::EnvFilter;
use tracing_subscriber::fmt::writer::BoxMakeWriter;

use crate::bridge;
use crate::bridge::window::{self, Window};
use crate::table::Table;

// `TRANSLATIONS`, every language of the interface, and `SOURCE`, that of its
// source text.
include!(concat!(env!("OUT_DIR"), "/translations.rs"));

#[derive(Debug, Parser)]
#[command(version, about)]
struct Cli {
    /// Shows the books of these directories in place of those of the drives.
    #[arg(value_name = "DIRECTORY")]
    directories: Vec<PathBuf>,
}

/// Runs with these arguments, the first being the name of the program. Tells
/// whether nothing failed.
pub fn main(arguments: impl IntoIterator<Item = OsString>) -> bool {
    start_log();
    match run(Cli::parse_from(arguments)) {
        Ok(0) => true,
        Ok(code) => {
            error!(code, "the event loop failed");
            false
        }
        Err(error) => {
            error!("{error:#}");
            false
        }
    }
}

/// Writes what happens from now on, once for the whole process.
fn start_log() {
    let started = tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .with_writer(log())
        .with_ansi(false)
        .try_init();
    // Android may have started it for the downloads already.
    drop(started);
}

/// The same, where Android starts the application without its window.
#[cfg(target_os = "android")]
pub fn log_to_android() {
    start_log();
}

/// Where to write what happens.
#[cfg(not(target_os = "android"))]
fn log() -> BoxMakeWriter {
    BoxMakeWriter::new(std::io::stderr)
}

/// Where to write what happens: Android shows the standard error to nobody.
#[cfg(target_os = "android")]
fn log() -> BoxMakeWriter {
    BoxMakeWriter::new(|| android::Log(c"BathynomosReader"))
}

/// Hears the controllers for the window.
#[cfg(not(target_os = "android"))]
fn listen(window: &Window) -> anyhow::Result<()> {
    let listener = window
        .listener()
        .ok_or_else(|| anyhow!("the window is gone"))?;
    bathynomos_controller::listen(
        BUTTONS,
        !bathynomos::swaps_confirm(),
        updates::before(listener),
    )
    .context("cannot listen to the controllers")?;
    Ok(())
}

/// Hears the remote and the controllers for the window.
#[cfg(target_os = "android")]
fn listen(window: &Window) -> anyhow::Result<()> {
    let gone = || anyhow!("the window is gone");
    android::listen(
        BUTTONS,
        updates::before(window.listener().ok_or_else(gone)?),
        None,
        updates::before_going_back(window.returner().ok_or_else(gone)?),
    );
    Ok(())
}

/// The first of these languages that the interface speaks, and its translation.
fn interface(preferred: &[String]) -> (&'static str, &'static [u8]) {
    let offered: Vec<_> = TRANSLATIONS.iter().map(|(name, _)| *name).collect();
    TRANSLATIONS[choose(preferred, &offered).unwrap_or(SOURCE)]
}

fn kept() -> anyhow::Result<Kept> {
    let directory = files::state().ok_or_else(|| anyhow!("there is no home directory"))?;
    Ok(Kept::new(directory))
}

/// The books of the reader, and their copies, which go on from now on: the same for the
/// whole process, that Android may start without a window.
pub fn library() -> anyhow::Result<Arc<Library>> {
    static OPENED: Mutex<Option<Arc<Library>>> = Mutex::new(None);
    let mut opened = OPENED.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(library) = &*opened {
        return Ok(Arc::clone(library));
    }
    let kept = kept()?;
    let books = files::data().ok_or_else(|| anyhow!("there is no home directory"))?;
    let store = Store::new(books.join("books"));
    let places = kept
        .places()
        .context("cannot read where the books were left")?;
    let cache = files::cache();
    let of_drives = cache
        .as_ref()
        .and_then(|cache| files::covers_of_drives(cache.join("covers-of-drives")));
    let drives = Arc::new(Drives::new(DRIVES, places).keeping(of_drives));
    let covers = cache.and_then(|cache| files::covers(cache.join("covers")));
    let library = Library::open(&kept, store, covers, None, None, drives)
        .context("cannot read what was kept")?;
    *opened = Some(Arc::clone(&library));
    Ok(library)
}

fn run(cli: Cli) -> anyhow::Result<i32> {
    bridge::init();
    window::give_memory_back();
    let mut app = QGuiApplication::new();
    let (language, translation) = interface(&languages());
    speak(language, translation);
    let directory = files::state().ok_or_else(|| anyhow!("there is no home directory"))?;
    let chosen_updates = directory.join("updates.json");
    let preferences = Preferences {
        pairs: true,
        arrangement: Arrangement::of_locale(language),
        text: Text::default(),
    };
    let mut session =
        Session::open(kept()?, library()?, preferences).context("cannot read what was kept")?;
    #[cfg(target_os = "android")]
    session
        .state
        .offer_mobile_data(session.library().allows_mobile_data());
    #[cfg(target_os = "android")]
    session.state.limit_drives(android::access_to_drives());
    if let Some(cache) = files::cache() {
        updates::start(Application {
            name: "bathynomos-reader",
            title: "Reader",
            language,
            version: env!("CARGO_PKG_VERSION"),
            state: chosen_updates,
            cache: cache.join("updates"),
        })
        .context("cannot start a thread")?;
    }
    if updates::are_offered() {
        session.state.offer_updates(updates::show);
    }
    let window = Window::open(Table::new(session), cli.directories)?;
    info!("the window is open");
    listen(&window)?;
    let app = app
        .as_mut()
        .ok_or_else(|| anyhow!("the Qt application could not be created"))?;
    Ok(app.exec())
}
