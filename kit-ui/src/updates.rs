//! The updates of the application: the `Updates` QML singleton, its page
//! (`UpdatesDialog`) and the notice on the home (`UpdateNotice`).
//!
//! The application looks for a newer version while its home shows, once it has
//! started and then every day, unless the switch is off. It never installs anything:
//! on a phone or a tablet, the browser downloads the file, which the user opens.
//! Elsewhere, the page tells where the newer version is. BathynomOS updates its applications itself.

// The code that cxx-qt generates.
#![allow(unsafe_code)]

mod page;

use std::path::PathBuf;
use std::pin::Pin;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::SystemTime;
use std::{fs, io};

use bathynomos_controller::buttons::Button;
use bathynomos_controller::{Change, Heard};
use bathynomos_kit::releases::{self, Release, Version};
use bathynomos_kit::worker::Worker;
use bathynomos_kit::{bathynomos, files, news};
use cxx_qt::{CxxQtThread, CxxQtType, Threading};
use cxx_qt_lib::{QString, QStringList};
use tracing::{info, warn};

use page::{Focus, Order, Page, Rest, Stage};

/// What tells the versions up to the one that runs, by language, English first.
const CHANGELOGS: [(&str, &str); 2] = [
    ("en", include_str!("../../changelog/en.md")),
    ("fr", include_str!("../../changelog/fr.md")),
];

#[cxx_qt::bridge(namespace = "bathynomos::kit")]
pub mod ffi {
    #[qml_element]
    qnamespace!("bathynomos::Updating");

    /// What there is to say of the updates.
    #[qenum]
    #[namespace = "bathynomos::Updating"]
    enum Stage {
        UpToDate,
        Looking,
        /// Nothing answered.
        NotFound,
        Available,
    }

    /// What has the focus in the page.
    #[qenum]
    #[namespace = "bathynomos::Updating"]
    enum Part {
        Switch,
        Leaving,
        Acting,
    }

    // SAFETY: a type from cxx-qt-lib, declared with the header that defines
    // it.
    #[namespace = ""]
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
        include!("cxx-qt-lib/qstringlist.h");
        type QStringList = cxx_qt_lib::QStringList;
    }

    extern "RustQt" {
        #[qobject]
        #[qml_element]
        #[qml_singleton]
        /// Whether the page is open.
        #[qproperty(bool, open, READ, NOTIFY = changed)]
        #[qproperty(Stage, stage, READ, NOTIFY = changed)]
        #[qproperty(Part, focus, READ, NOTIFY = changed)]
        /// Whether the application looks by itself.
        #[qproperty(bool, looks, READ, NOTIFY = changed)]
        /// The user has not been told of the newer version.
        #[qproperty(bool, news, READ, NOTIFY = changed)]
        /// The one that runs.
        #[qproperty(QString, version, READ, NOTIFY = changed)]
        /// The one that is released, or empty.
        #[qproperty(QString, newer, READ, NOTIFY = changed)]
        /// Of its file, in millions of bytes.
        #[qproperty(i32, size, READ, NOTIFY = changed)]
        /// Where a person finds it; empty when the browser downloads it.
        #[qproperty(QString, page, READ, NOTIFY = changed)]
        /// What is new in the version that runs, or since then in a newer one.
        #[qproperty(QStringList, whats_new, cxx_name = "whatsNew", READ, NOTIFY = changed)]
        /// Goes up as a controller reads on in the news, and down as it goes back.
        #[qproperty(i32, steps, READ, NOTIFY = changed)]
        type Updates = super::UpdatesRust;

        #[qsignal]
        fn changed(self: Pin<&mut Updates>);

        /// The home shows.
        #[qinvokable]
        #[cxx_name = "atHome"]
        fn at_home(self: &Updates);

        /// The user was told of the newer version.
        #[qinvokable]
        fn tell(self: &Updates);

        /// Opens the page.
        #[qinvokable]
        fn show(self: &Updates);

        /// Does what this part of the page does.
        #[qinvokable]
        fn choose(self: &Updates, part: Part);

        /// Whether the rest of the news is above or below what shows of them.
        #[qinvokable]
        fn place(self: &Updates, above: bool, below: bool);

        /// Takes a key of a keyboard: whether the page is open.
        #[qinvokable]
        fn press(self: &Updates, key: i32) -> bool;
    }

    impl cxx_qt::Threading for Updates {}
    impl cxx_qt::Initialize for Updates {}
}

/// Which application this is, and where it keeps things.
pub struct Application {
    /// What its files start with.
    pub name: &'static str,
    /// What a person calls it.
    pub title: &'static str,
    /// The language of its interface.
    pub language: &'static str,
    pub version: &'static str,
    /// What the user chose.
    pub state: PathBuf,
    /// Where the versions that installed their updates left a file.
    pub cache: PathBuf,
}

struct Updates {
    page: Page,
    application: Application,
    worker: Worker,
}

/// `None` where the application does not update itself.
static UPDATES: Mutex<Option<Updates>> = Mutex::new(None);
/// The singleton of the view, once it has asked for it.
static VIEW: Mutex<Option<CxxQtThread<ffi::Updates>>> = Mutex::new(None);

pub struct UpdatesRust {
    open: bool,
    stage: ffi::Stage,
    focus: ffi::Part,
    looks: bool,
    news: bool,
    version: QString,
    newer: QString,
    size: i32,
    page: QString,
    whats_new: QStringList,
    steps: i32,
}

impl Default for UpdatesRust {
    fn default() -> Self {
        let updates = updates();
        let Some(Updates {
            page, application, ..
        }) = &*updates
        else {
            return Self::of(&Page::default(), "");
        };
        Self::of(page, application.version)
    }
}

impl UpdatesRust {
    fn of(page: &Page, version: &str) -> Self {
        let newer = page.newer();
        let megabytes = newer.map_or(0, |release| release.size.div_ceil(1_000_000));
        Self {
            open: page.is_open(),
            stage: match page.stage() {
                Stage::UpToDate => ffi::Stage::UpToDate,
                Stage::Looking => ffi::Stage::Looking,
                Stage::NotFound => ffi::Stage::NotFound,
                Stage::Available => ffi::Stage::Available,
            },
            focus: match page.focus() {
                Focus::Switch => ffi::Part::Switch,
                Focus::Leaving => ffi::Part::Leaving,
                Focus::Acting => ffi::Part::Acting,
            },
            looks: page.choice.looks,
            news: page.has_news(),
            version: version.into(),
            newer: newer
                .map(|release| release.version.to_string())
                .unwrap_or_default()
                .into(),
            size: i32::try_from(megabytes).unwrap_or(i32::MAX),
            page: if page.has_browser() {
                ""
            } else {
                releases::PAGE
            }
            .into(),
            whats_new: page.news().iter().map(QString::from).collect(),
            steps: page.steps(),
        }
    }
}

impl cxx_qt::Initialize for ffi::Updates {
    fn initialize(self: Pin<&mut Self>) {
        *VIEW.lock().unwrap_or_else(PoisonError::into_inner) = Some(self.qt_thread());
    }
}

impl ffi::Updates {
    fn at_home(&self) {
        act(|page| page.look_if_due(SystemTime::now()));
    }

    fn tell(&self) {
        act(Page::tell);
    }

    fn show(&self) {
        show();
    }

    fn choose(&self, part: ffi::Part) {
        let part = match part {
            ffi::Part::Switch => Focus::Switch,
            ffi::Part::Acting => Focus::Acting,
            _ => Focus::Leaving,
        };
        act(|page| page.choose(part));
    }

    fn place(&self, above: bool, below: bool) {
        if let Some(it) = &mut *updates() {
            it.page.place(Rest { above, below });
        }
    }

    fn press(&self, key: i32) -> bool {
        // Those of Qt.
        let button = match key {
            0x0100_0013 => Some(Button::Up),
            0x0100_0015 => Some(Button::Down),
            0x0100_0012 => Some(Button::Left),
            0x0100_0014 => Some(Button::Right),
            0x0100_0004 => Some(Button::Confirm),
            0x0100_0000 => Some(Button::Back),
            _ => None,
        };
        is_open() && {
            if let Some(button) = button {
                press(button);
            }
            true
        }
    }
}

/// Has the application look for its updates, unless BathynomOS runs it. Called once,
/// before the view is loaded.
pub fn start(application: Application) -> io::Result<()> {
    if bathynomos::is_there() {
        return Ok(());
    }
    if let Err(error) = fs::remove_dir_all(&application.cache)
        && error.kind() != io::ErrorKind::NotFound
    {
        warn!(%error, "an old update stays on the disk");
    }
    let choice = files::read(&application.state).unwrap_or_else(|error| {
        warn!(%error, "what was chosen for the updates is lost");
        None
    });
    let version = application.version.parse().ok();
    let known = CHANGELOGS
        .iter()
        .find(|(language, _)| *language == application.language);
    let (_, changelog) = known.unwrap_or(&CHANGELOGS[0]);
    let news = news::read(changelog, application.title, |it| Some(it) == version);
    *updates() = Some(Updates {
        page: Page::new(
            choice.unwrap_or_default(),
            version,
            news,
            system::has_browser(),
        ),
        application,
        worker: Worker::new("updates")?,
    });
    Ok(())
}

/// Whether the settings lead to the page.
pub fn are_offered() -> bool {
    updates().is_some()
}

/// Opens the page.
pub fn show() {
    act(|page| page.open(SystemTime::now()));
}

pub fn is_open() -> bool {
    updates().as_ref().is_some_and(|it| it.page.is_open())
}

/// Takes what is heard while the page is open; the rest goes to `hear`. A button
/// that was down as the page opened comes up for the application.
pub fn before(
    hear: Box<dyn Fn(Heard) -> bool + Send + Sync>,
) -> Box<dyn Fn(Heard) -> bool + Send + Sync> {
    Box::new(move |heard| match heard {
        Heard::Button(_, Change::Pressed(button)) if is_open() => {
            crate::touch::set_touched(false);
            press(button);
            true
        }
        heard => hear(heard),
    })
}

/// The same, for the gesture of the system that goes back.
pub fn before_going_back(
    go_back: Box<dyn Fn() -> bool + Send + Sync>,
) -> Box<dyn Fn() -> bool + Send + Sync> {
    Box::new(move || {
        if is_open() {
            press(Button::Back);
            true
        } else {
            go_back()
        }
    })
}

fn press(button: Button) {
    act(|page| page.press(button));
}

fn updates() -> MutexGuard<'static, Option<Updates>> {
    UPDATES.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Changes the page, does what follows, and shows it.
fn act(change: impl FnOnce(&mut Page) -> Option<Order>) {
    let mut updates = updates();
    let Some(it) = &mut *updates else {
        return;
    };
    if let Some(order) = change(&mut it.page) {
        it.obey(order);
    }
    drop(updates);
    let view = VIEW.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(view) = &*view {
        // Nothing shows it once the view is closed.
        let _ = view.queue(|mut view| {
            *view.as_mut().rust_mut() = UpdatesRust::default();
            view.changed();
        });
    }
}

/// A release, and what is new in it since our version.
fn with_news(
    release: Release,
    title: &str,
    language: &str,
    ours: Option<Version>,
) -> (Release, Vec<String>) {
    if Some(release.version) <= ours {
        return (release, Vec::new());
    }
    let changelog = release.changelog(language).unwrap_or_else(|error| {
        info!(%error, "what is new is not known");
        String::new()
    });
    let news = news::read(&changelog, title, |it| {
        Some(it) > ours && it <= release.version
    });
    (release, news)
}

impl Updates {
    fn obey(&mut self, order: Order) {
        match order {
            Order::Keep => {
                if let Err(error) = files::keep(&self.application.state, &self.page.choice) {
                    warn!(%error, "what was chosen for the updates is not kept");
                }
            }
            Order::Look => {
                let Application {
                    name,
                    title,
                    language,
                    version,
                    ..
                } = self.application;
                let ours = version.parse().ok();
                self.worker.run(move || {
                    let found = releases::newest(name)
                        .inspect_err(|error| info!(%error, "no release was found"))
                        .map(|newest| newest.map(|it| with_news(it, title, language, ours)));
                    act(|page| page.learn(found.ok(), SystemTime::now()));
                });
            }
            Order::Download(release) => {
                if !system::browse(&release.address) {
                    self.page.miss_browser();
                }
            }
        }
    }
}

/// What the system does of it.
#[cfg(not(target_os = "android"))]
mod system {
    pub fn has_browser() -> bool {
        false
    }

    pub fn browse(_: &str) -> bool {
        false
    }
}

#[cfg(target_os = "android")]
mod system {
    pub use crate::android::ffi::{browse, has_browser};
}
