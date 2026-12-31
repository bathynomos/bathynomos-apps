//! The program: puts the parts together, and runs until the listener leaves.

use std::ffi::OsString;
use std::path::PathBuf;

use anyhow::Context;
use bathynomos_audio_core::downloads;
use bathynomos_audio_core::server::keys::{KEYS, Keyring};
#[cfg(not(target_os = "android"))]
use bathynomos_kit::bathynomos;
use bathynomos_kit::covers::{self, Covers};
use bathynomos_kit::files;
#[cfg(target_os = "android")]
use bathynomos_kit::network::MobileData;
#[cfg(target_os = "android")]
use bathynomos_kit_ui::android;
use bathynomos_kit_ui::keyboard::BUTTONS;
use bathynomos_kit_ui::language::{choose, languages, speak};
use bathynomos_kit_ui::updates::{self, Application};
use clap::Parser;
use cxx_qt_lib::QGuiApplication;
use tracing::{error, info, warn};
use tracing_subscriber::EnvFilter;
use tracing_subscriber::fmt::writer::BoxMakeWriter;

use crate::bridge::{self, window::Window};
use crate::covers::WIDEST;
use crate::sources::Place;
use crate::stage::Stage;

// `TRANSLATIONS`, every language of the interface, and `SOURCE`, that of its
// source text.
include!(concat!(env!("OUT_DIR"), "/translations.rs"));

#[derive(Debug, Parser)]
#[command(version, about)]
struct Cli {
    /// Shows the songs of these directories, and not those of the drives that are
    /// plugged in.
    #[arg(value_name = "DIRECTORY")]
    directories: Vec<PathBuf>,
    /// Plays all of them, album after album.
    #[arg(long)]
    play: bool,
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
    BoxMakeWriter::new(|| android::Log(c"BathynomosAudio"))
}

/// Hears the controllers for the window.
#[cfg(not(target_os = "android"))]
fn listen(window: &Window) -> anyhow::Result<()> {
    let listener = window.listener().context("the window is gone")?;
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
    const GONE: &str = "the window is gone";
    android::listen(
        BUTTONS,
        updates::before(window.listener().context(GONE)?),
        None,
        updates::before_going_back(window.returner().context(GONE)?),
    );
    Ok(())
}

/// The first of these languages that the interface speaks, and its translation.
fn interface(preferred: &[String]) -> (&'static str, &'static [u8]) {
    let offered: Vec<_> = TRANSLATIONS.iter().map(|(name, _)| *name).collect();
    TRANSLATIONS[choose(preferred, &offered).unwrap_or(SOURCE)]
}

fn run(cli: Cli) -> anyhow::Result<i32> {
    bridge::init();
    let mut app = QGuiApplication::new();
    let (language, translation) = interface(&languages());
    speak(language, translation);
    let place = match cli.directories {
        none if none.is_empty() => Place::Drives,
        directories => Place::Directories(directories),
    };
    let kept_in = files::state("bathynomos-audio").context("there is no home directory")?;
    let downloaded_in = files::data("bathynomos-audio").context("there is no home directory")?;
    let mut stage = Stage::default();
    #[cfg(target_os = "android")]
    stage.limit_drives(android::access_to_drives());
    if let Some(cache) = files::cache("bathynomos-audio") {
        match Covers::open(cache.join("covers"), covers::MOST) {
            Ok(covers) => stage.keep_covers(covers),
            Err(error) => warn!(%error, "no cover can be kept on this device"),
        }
        updates::start(Application {
            name: "bathynomos-audio",
            title: "Audio",
            language,
            version: env!("CARGO_PKG_VERSION"),
            state: kept_in.join("updates.json"),
            cache: cache.join("updates"),
        })
        .context("cannot start a thread")?;
    }
    if updates::are_offered() {
        stage.offer_updates(updates::show);
    }
    if cli.play {
        stage.play_all();
    }
    #[cfg(target_os = "android")]
    stage.offer_mobile_data(MobileData::new(&kept_in).is_allowed());
    let keys = Keyring::new(kept_in.join(KEYS));
    #[cfg(target_os = "android")]
    let downloads = downloads::of_process(&kept_in, downloaded_in, WIDEST, keys);
    #[cfg(not(target_os = "android"))]
    let downloads = downloads::open(&kept_in, downloaded_in, WIDEST, keys);
    let window = Window::open(stage, place, kept_in, downloads, language)?;
    info!("the window is open");
    listen(&window)?;
    let app = app
        .as_mut()
        .context("the Qt application could not be created")?;
    Ok(app.exec())
}
