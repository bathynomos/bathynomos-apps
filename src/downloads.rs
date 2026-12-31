//! The films and the episodes copied from the server to the console, to watch
//! them without it.

use std::collections::HashSet;
use std::fs;
use std::io;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::Arc;
#[cfg(target_os = "android")]
use std::sync::{Mutex, PoisonError};

use bathynomos_kit::copying::{self, Halt, Part};
pub use bathynomos_kit::downloads::Progress;
use bathynomos_kit::downloads::{self, Content, Going, State, Underway};
use bathynomos_kit::files;
use bathynomos_kit::jellyfin::Account;
use serde::{Deserialize, Serialize};
use tracing::warn;
use uuid::Uuid;

use crate::artwork::{Art, Gallery};
use crate::directories::Directories;
use crate::jellyfin::{Error, Server};
use crate::library::{self, EpisodeVideo, Library, Title, sort_key};
use crate::pictures::{Kind, Picture};
use crate::playback::Course;
use crate::tracks::SubtitlesFile;

/// What is remembered of a video.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Film {
    video: String,
    title: Title,
    /// `None` for a film.
    episode: Option<EpisodeVideo>,
    /// The files of those that the server gave.
    pictures: Vec<String>,
    /// In the same directory.
    subtitles: Vec<SubtitlesFile>,
    intro: Option<Range<f64>>,
    credits: Option<f64>,
}

impl Film {
    /// The pictures of what it is, on the server: of what they are, their version, and the
    /// name of their file.
    fn pictures(&self) -> impl Iterator<Item = (Kind, &str, &str, &'static str)> {
        let (title, art) = (self.title.id.as_str(), &self.title.pictures);
        let still = self
            .episode
            .as_ref()
            .and_then(|it| it.episode.still.as_ref());
        [
            (Kind::Poster, title, &art.poster, "poster"),
            (Kind::Backdrop, title, &art.backdrop, "backdrop"),
            (Kind::Logo, title, &art.logo, "logo"),
        ]
        .into_iter()
        .filter_map(|(kind, of, version, file)| Some((kind, of, version.as_deref()?, file)))
        .chain(still.map(|still| (Kind::Still, &*self.video, &**still, "still")))
    }
}

#[derive(Clone, PartialEq)]
struct Viewer {
    account: Account,
    /// Has a directory for each viewer.
    directory: PathBuf,
}

struct Films;

impl Content for Films {
    type What = Film;
    type Owner = Viewer;

    const FILE: &'static str = "film";

    fn id(film: &Film) -> &str {
        &film.video
    }

    fn home(viewer: &Viewer) -> Option<PathBuf> {
        within(&viewer.directory, &viewer.account.session.viewer)
    }

    fn all(viewer: &Viewer) -> Option<PathBuf> {
        Self::home(viewer)
    }

    fn place(viewer: &Viewer, video: &str) -> Option<PathBuf> {
        within(&Self::home(viewer)?, video)
    }

    /// What the server cannot give is left out.
    fn gather(going: &Going<'_, Self>, viewer: &Viewer, film: &mut Film) -> Result<(), Halt> {
        let (server, session) = (Server::of(&viewer.account), &viewer.account.session);
        film.subtitles.clear();
        let subtitles = given(server.subtitles(session, &film.video))?;
        for (place, file) in subtitles.into_iter().flatten().enumerate() {
            going.go_on()?;
            let extension = file.location.rsplit('.').next().unwrap_or_default();
            let name = format!("subtitles-{place}.{extension}");
            if let Some(content) = given(server.subtitles_file(&file.location))? {
                files::replace(&going.directory().join(&name), &content)?;
                film.subtitles.push(SubtitlesFile {
                    location: name,
                    ..file
                });
            }
        }
        going.go_on()?;
        if let Some(course) = given(server.course(session, &film.video))? {
            (film.intro, film.credits) = (course.intro, course.credits);
        }
        let mut pictures = Vec::new();
        for (kind, of, version, file) in film.pictures() {
            going.go_on()?;
            let picture = Picture {
                kind,
                of: of.to_owned(),
                version: version.to_owned(),
                width: width(kind),
            };
            if let Some(content) = given(server.picture(&picture))? {
                files::replace(&going.directory().join(file), &content)?;
                pictures.push(file.to_owned());
            }
        }
        film.pictures = pictures;
        Ok(())
    }

    fn part(
        viewer: &Viewer,
        video: &str,
        start: u64,
        length: u64,
        version: Option<&str>,
    ) -> Result<Part, Halt> {
        Ok(Server::of(&viewer.account).part(video, start, length, version)?)
    }
}

/// What goes with a film: `None` when the server fails to give it, but an error
/// when it may give it later.
fn given<T>(read: Result<T, Error>) -> Result<Option<T>, Halt> {
    match read {
        Ok(content) => Ok(Some(content)),
        Err(error) if error.is_absence() || matches!(error, Error::Refused) => Err(error.into()),
        Err(error) => {
            warn!(%error, "something that goes with the film is missing");
            Ok(None)
        }
    }
}

/// In pixels, as wide as a television shows it.
fn width(kind: Kind) -> u32 {
    match kind {
        Kind::Backdrop => 1920,
        Kind::Still => 1000,
        _ => 800,
    }
}

/// A copy, whole or on its way, as a list of them tells of it.
#[derive(Debug, Clone, PartialEq)]
pub struct Copy {
    pub video: String,
    pub title: Title,
    /// `None` for a film.
    pub episode: Option<EpisodeVideo>,
    pub progress: Progress,
    /// In bytes, once it is known.
    pub size: Option<u64>,
}

/// A video to play without the server.
#[derive(Debug, Clone, PartialEq)]
pub struct Local {
    pub file: PathBuf,
    pub subtitles: Vec<SubtitlesFile>,
    /// `None` when only the server can tell.
    pub course: Option<Course>,
}

pub struct Downloads {
    /// Has a directory for each viewer.
    directory: PathBuf,
    films: Arc<downloads::Downloads<Films>>,
}

/// Those of the application, which may use mobile data as its owner chose, and
/// follow what the system says of the network.
pub fn open(kept_in: &Directories) -> io::Result<Arc<Downloads>> {
    let downloads = Downloads::new(kept_in.downloads(), || {})?;
    downloads.allow_metered(kept_in.mobile_data().is_allowed());
    downloads.films.follow_network();
    let account = match files::read::<Account>(&kept_in.account()) {
        Err(error) if !files::is_damage(&error) => {
            warn!(%error, "films that nobody can watch may be left on this device");
            return Ok(Arc::new(downloads));
        }
        account => account.ok().flatten(),
    };
    downloads.remove_others(account.as_ref());
    Ok(Arc::new(downloads))
}

/// The same for the whole process, which on Android also copies without a
/// window.
#[cfg(target_os = "android")]
pub fn of_process(kept_in: &Directories) -> io::Result<Arc<Downloads>> {
    static OPENED: Mutex<Option<Arc<Downloads>>> = Mutex::new(None);
    let mut opened = OPENED.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(downloads) = &*opened {
        return Ok(Arc::clone(downloads));
    }
    let downloads = open(kept_in)?;
    downloads.be(kept_in.read_account());
    *opened = Some(Arc::clone(&downloads));
    Ok(downloads)
}

impl Downloads {
    /// Calls `report`, from another thread, when what is told here has changed.
    pub fn new(directory: PathBuf, report: impl Fn() + Send + Sync + 'static) -> io::Result<Self> {
        Ok(Self {
            directory,
            films: Arc::new(downloads::Downloads::new(report)?),
        })
    }

    fn read<T>(&self, read: impl FnOnce(&State<Films>) -> T) -> T {
        self.films.copies().read(read)
    }

    /// Calls `report` instead from now on.
    pub fn watch(&self, report: impl Fn() + Send + Sync + 'static) {
        self.films.watch(report);
    }

    /// Tells of the downloads of this viewer, once they are read, and goes on
    /// with those that are not whole.
    pub fn be(&self, account: Option<Account>) {
        self.films.be(account.map(|account| Viewer {
            account,
            directory: self.directory.clone(),
        }));
    }

    /// Removes those of all the viewers but this one, and nothing else that may be beside
    /// them.
    fn remove_others(&self, account: Option<&Account>) {
        let directory = self.directory.clone();
        let kept = account.and_then(|it| within(&directory, &it.session.viewer));
        self.films.copies().write(move || {
            let entries = match fs::read_dir(&directory) {
                Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
                entries => entries?,
            };
            for entry in entries {
                let path = entry?.path();
                let name = path.file_name().and_then(|name| name.to_str());
                let is_of_viewer = name.is_some_and(|name| Uuid::parse_str(name).is_ok());
                if is_of_viewer
                    && Some(&path) != kept.as_ref()
                    && let Err(error) = fs::remove_dir_all(path)
                {
                    warn!(%error, "films that nobody can watch are left on this device");
                }
            }
            Ok(())
        });
    }

    /// Copies a film, or an episode of a series.
    pub fn add(&self, title: Title, video: String, episode: Option<EpisodeVideo>) {
        self.films.add([Film {
            video,
            title,
            episode,
            pictures: Vec::new(),
            subtitles: Vec::new(),
            intro: None,
            credits: None,
        }]);
    }

    pub fn remove(&self, video: &str) {
        self.films.remove(HashSet::from([video.to_owned()]));
    }

    /// Nothing is copied while the server gives a video to watch.
    pub fn hold(&self, is_held: bool) {
        self.films.hold(is_held);
    }

    /// What is billed by the byte is left alone, unless the viewer allows it.
    pub fn meet_network(&self, is_metered: bool) {
        self.films.meet_network(is_metered);
    }

    pub fn allow_metered(&self, is_allowed: bool) {
        self.films.allow_metered(is_allowed);
    }

    /// The name of the film or of the series that is copied, until all are whole.
    pub fn underway(&self) -> Option<Underway> {
        self.read(|state| state.underway(|film| &film.title.name))
    }

    /// Gives up all those that wait to be whole.
    pub fn cancel(&self) {
        self.films.cancel();
    }

    /// The server is back.
    pub fn resume(&self) {
        self.films.resume();
    }

    pub fn progress(&self, video: &str) -> Option<Progress> {
        self.read(|state| state.progress(video))
    }

    /// In bytes, once it is known.
    pub fn size(&self, video: &str) -> Option<u64> {
        self.read(|state| state.size(video))
    }

    /// The video of a film that was asked for: it may not be the one that the
    /// server would play now, when it has several.
    pub fn of_film(&self, title: &str) -> Option<String> {
        self.read(|state| {
            let mut films = state.all().filter(|it| it.episode.is_none());
            Some(films.find(|it| it.title.id == title)?.video.clone())
        })
    }

    /// `None` until it is whole.
    pub fn local(&self, video: &str) -> Option<Local> {
        self.read(|state| {
            let film = state.whole().find(|it| it.video == video)?;
            let directory = Films::place(state.owner()?, video)?;
            let subtitles = film.subtitles.iter().map(|file| SubtitlesFile {
                location: directory
                    .join(&file.location)
                    .to_string_lossy()
                    .into_owned(),
                ..file.clone()
            });
            Some(Local {
                subtitles: subtitles.collect(),
                course: Some(Course {
                    intro: film.intro.clone(),
                    credits: film.credits,
                    ..Course::default()
                }),
                file: directory.join(Films::FILE),
            })
        })
    }

    /// Whether nothing can be watched without the server.
    pub fn is_empty(&self) -> bool {
        self.read(|state| state.whole().next().is_none())
    }

    /// All of the viewer's, the last asked for at the end.
    pub fn copies(&self) -> Vec<Copy> {
        self.read(|state| {
            let copy = |film: &Film| {
                Some(Copy {
                    video: film.video.clone(),
                    title: film.title.clone(),
                    episode: film.episode.clone(),
                    progress: state.progress(&film.video)?,
                    size: state.size(&film.video),
                })
            };
            state.all().filter_map(copy).collect()
        })
    }

    /// What the disk of the copies has left, in bytes.
    pub fn free_space(&self) -> Option<u64> {
        copying::free_space(&self.directory).ok()
    }

    /// The videos that are whole.
    pub fn done(&self) -> Vec<String> {
        self.read(|state| state.whole().map(|it| it.video.clone()).collect())
    }

    /// Their pictures.
    pub fn gallery(&self) -> Gallery {
        self.read(|state| {
            let Some(viewer) = state.owner() else {
                return Gallery::new();
            };
            let films = state.whole();
            films
                .filter_map(|film| Some((film, Films::place(viewer, &film.video)?)))
                .flat_map(|(film, directory)| {
                    let is_here = |file: &str| film.pictures.iter().any(|it| it == file);
                    let pictures = film.pictures().filter(move |(.., file)| is_here(file));
                    pictures.map(move |(kind, of, version, file)| {
                        let art = Art::of_server(directory.join(file), version.to_owned());
                        ((kind, of.to_owned()), art)
                    })
                })
                .collect()
        })
    }

    /// What can be watched without the server, which gave `known` before.
    pub fn library(&self, known: &Library) -> Library {
        self.read(|state| {
            let mut library = Library {
                channels: Some(Vec::new()),
                viewer: known.viewer.clone(),
                companion: known.companion.clone(),
                people: known.people.clone(),
                ..Library::default()
            };
            let mut titles = HashSet::new();
            for film in state.whole() {
                let id = film.title.id.as_str();
                if titles.insert(id) {
                    let title = known.title(id).unwrap_or(&film.title);
                    library.titles.push(title.clone());
                }
                if let Some(episode) = &film.episode {
                    let mut read = known.episodes(id).iter();
                    let read = read.find(|it| it.video == episode.video);
                    let episodes = library.episodes.entry(id.to_owned()).or_default();
                    episodes.push(read.unwrap_or(episode).clone());
                }
            }
            library.titles.sort_by_cached_key(|it| sort_key(&it.name));
            for episodes in library.episodes.values_mut() {
                library::sort_episodes(episodes);
            }
            let is_here = |started: &&library::Started| {
                state.whole().any(|film| match &film.episode {
                    Some(episode) => episode.video == started.video,
                    None => film.title.id == started.title,
                })
            };
            library.started = known.started.iter().filter(is_here).cloned().collect();
            mark(&mut library, state);
            library
        })
    }

    /// Tells which titles are here, and adds what the server has no more.
    pub fn complete(&self, library: &mut Library) {
        self.read(|state| {
            let mut alone = Library::default();
            for film in state.whole() {
                let id = film.title.id.as_str();
                let is_known = library.title(id).is_some();
                if !is_known && alone.title(id).is_none() {
                    alone.titles.push(film.title.clone());
                }
                let Some(episode) = &film.episode else {
                    continue;
                };
                let episodes = if is_known {
                    // Those that were never read will come from the server.
                    library.episodes.get_mut(id)
                } else {
                    Some(alone.episodes.entry(id.to_owned()).or_default())
                };
                if let Some(episodes) = episodes
                    && episodes.iter().all(|it| it.video != episode.video)
                {
                    episodes.push(episode.clone());
                    library::sort_episodes(episodes);
                }
            }
            alone.titles.sort_by_cached_key(|it| sort_key(&it.name));
            library.join(alone);
            mark(library, state);
        });
    }
}

fn mark(library: &mut Library, state: &State<Films>) {
    let here: HashSet<_> = state.whole().map(|it| it.title.id.as_str()).collect();
    for title in &mut library.titles {
        title.is_downloaded = here.contains(title.id.as_str());
    }
}

/// The name comes from the server, and must not lead out of the directory.
fn within(directory: &Path, name: &str) -> Option<PathBuf> {
    let is_proper = !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-');
    is_proper.then(|| directory.join(name))
}
