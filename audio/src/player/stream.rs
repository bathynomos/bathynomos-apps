//! Has libmpv read the files that a server only gives in parts, to who shows their key.

#![allow(unsafe_code)]

use std::collections::HashMap;
use std::ffi::{CStr, c_char, c_int, c_void};
use std::io::{self, Read};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, SyncSender};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};
use std::{slice, thread};

use bathynomos_audio_core::server::{Error, Server};
use bathynomos_kit::http;
use libmpv2::{Mpv, mpv_error};
use libmpv2_sys as sys;
use tracing::{error, warn};

const SCHEME: &CStr = c"parts";
/// In bytes. An answer that waits for a listener who is slower would be cut.
const PART: u64 = 4 << 20;
/// What is read of an answer at once, in bytes, and how many of these wait to be heard.
const PIECE: usize = 64 << 10;
const AHEAD: usize = 8;
/// How long a server that is gone is waited for.
const PATIENCE: Duration = Duration::from_secs(30);
const REST: Duration = Duration::from_secs(1);
/// How long it may take to see that nobody waits any more.
const NAP: Duration = Duration::from_millis(50);

/// A file of a server, and what the server calls it.
type File = (Arc<dyn Server>, String);

/// The files that libmpv may open, by their numbers.
#[derive(Default)]
pub struct Files {
    all: Mutex<HashMap<u64, File>>,
    next: AtomicU64,
}

impl Files {
    /// Those of a player. They last as long as the application, as libmpv can read them
    /// until it ends.
    pub fn of(mpv: &Mpv) -> Result<&'static Self, libmpv2::Error> {
        let files: &'static Self = Box::leak(Box::default());
        // SAFETY: the client is valid, and the files are never freed.
        let added = unsafe {
            let user_data = std::ptr::from_ref(files).cast_mut().cast();
            sys::mpv_stream_cb_add_ro(mpv.ctx.as_ptr(), SCHEME.as_ptr(), user_data, Some(open))
        };
        if added < 0 {
            return Err(libmpv2::Error::Raw(added));
        }
        Ok(files)
    }

    /// The address where libmpv finds this file.
    pub fn put(&self, server: Arc<dyn Server>, song: String) -> String {
        let number = self.next.fetch_add(1, Ordering::Relaxed);
        lock(&self.all).insert(number, (server, song));
        format!("{}://{number}", SCHEME.to_string_lossy())
    }

    /// None of those that there are will be opened again.
    pub fn clear(&self) {
        lock(&self.all).clear();
    }

    fn at(&self, address: &str) -> Option<File> {
        let (_, number) = address.split_once("://")?;
        lock(&self.all).get(&number.parse().ok()?).cloned()
    }
}

/// A file that libmpv reads.
struct Open {
    reading: Mutex<Reading>,
    /// Nobody waits for it any more.
    is_given_up: AtomicBool,
}

struct Reading {
    server: Arc<dyn Server>,
    song: String,
    /// Where it is in the file, in bytes.
    place: u64,
    /// Known once the server has answered.
    size: Option<u64>,
    version: Option<String>,
    /// What the server gives from there on, until the end of a part.
    answer: Option<Receiver<Told>>,
    /// What came of it and is not read yet.
    piece: Bytes,
}

type Bytes = io::Cursor<Vec<u8>>;

/// What comes of a part.
enum Told {
    Begun { size: u64, version: Option<String> },
    Piece(Vec<u8>),
    Failed(Error),
}

impl Open {
    fn new((server, song): File) -> Self {
        Self {
            reading: Mutex::new(Reading {
                server,
                song,
                place: 0,
                size: None,
                version: None,
                answer: None,
                piece: Bytes::default(),
            }),
            is_given_up: AtomicBool::new(false),
        }
    }

    /// `None` when the server does not tell it.
    fn size(&self) -> Option<u64> {
        let mut reading = lock(&self.reading);
        while reading.size.is_none() {
            self.wait(&mut reading)?;
        }
        reading.size
    }

    /// Nothing at the end of the file, and `None` when it cannot be read.
    fn read(&self, into: &mut [u8]) -> Option<usize> {
        let mut reading = lock(&self.reading);
        loop {
            let count = reading.piece.read(into).ok()?;
            reading.place += count as u64;
            if count > 0 || into.is_empty() || reading.size.is_some_and(|it| reading.place >= it) {
                return Some(count);
            }
            self.wait(&mut reading)?;
        }
    }

    /// Waits for more of the file, as long as the server may come back. `None` when nothing
    /// more is to come, or when nobody waits.
    fn wait(&self, reading: &mut Reading) -> Option<()> {
        let since = Instant::now();
        while !self.is_given_up.load(Ordering::Relaxed) {
            let answer = match reading.answer.take() {
                Some(answer) => answer,
                None => reading.ask()?,
            };
            let told = answer.recv_timeout(NAP);
            reading.answer = Some(answer);
            match told {
                Ok(Told::Begun { size, version }) => {
                    let is_same = reading.version.is_none() || reading.version == version;
                    if !is_same || reading.size.is_some_and(|it| it != size) {
                        warn!("a file of a server is not the one that was begun");
                        reading.answer = None;
                        return None;
                    }
                    reading.version = version;
                    if reading.size.replace(size).is_none() {
                        return Some(());
                    }
                }
                Ok(Told::Piece(piece)) => {
                    reading.piece = Bytes::new(piece);
                    return Some(());
                }
                Ok(Told::Failed(Error::Http(error)))
                    if error.is_absence() && since.elapsed() < PATIENCE =>
                {
                    reading.answer = None;
                    self.rest();
                }
                Ok(Told::Failed(error)) => {
                    warn!(%error, "a file of a server is not read");
                    return None;
                }
                // The part ended.
                Err(RecvTimeoutError::Disconnected) => reading.answer = None,
                Err(RecvTimeoutError::Timeout) => {}
            }
        }
        None
    }

    fn rest(&self) {
        let since = Instant::now();
        while since.elapsed() < REST && !self.is_given_up.load(Ordering::Relaxed) {
            thread::sleep(NAP);
        }
    }
}

impl Reading {
    /// Asks for what comes next, on a thread that ends with it, or once nobody listens: a
    /// server that does not answer keeps nobody waiting so.
    fn ask(&self) -> Option<Receiver<Told>> {
        let (tell, told) = mpsc::sync_channel(AHEAD);
        let (server, song) = (Arc::clone(&self.server), self.song.clone());
        let (start, version) = (self.place, self.version.clone());
        let asking = thread::Builder::new().name("part".to_owned());
        let asking = asking.spawn(move || {
            if let Err(error) = give(&*server, &song, start, version.as_deref(), &tell) {
                // The listener may have left.
                let _ = tell.send(Told::Failed(error));
            }
        });
        if let Err(error) = asking {
            error!(%error, "a file of a server is not asked for");
            return None;
        }
        Some(told)
    }
}

fn give(
    server: &dyn Server,
    song: &str,
    start: u64,
    version: Option<&str>,
    tell: &SyncSender<Told>,
) -> Result<(), Error> {
    let mut part = server.part(song, start, PART, version)?;
    // The file is not the one that was begun.
    if part.start != start {
        return Err(http::Error::Missing.into());
    }
    let begun = Told::Begun {
        size: part.size,
        version: part.version,
    };
    if tell.send(begun).is_err() {
        return Ok(());
    }
    let mut piece = vec![0; PIECE];
    let mut is_empty = start < part.size;
    loop {
        match part.content.read(&mut piece) {
            Ok(0) if is_empty => return Err(cut(io::ErrorKind::UnexpectedEof.into())),
            Ok(0) => return Ok(()),
            Ok(count) => {
                is_empty = false;
                if tell.send(Told::Piece(piece[..count].to_vec())).is_err() {
                    return Ok(());
                }
            }
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(error) => return Err(cut(error)),
        }
    }
}

fn cut(error: io::Error) -> Error {
    http::Error::from(ureq::Error::Io(error)).into()
}

unsafe extern "C" fn open(
    files: *mut c_void,
    address: *mut c_char,
    into: *mut sys::mpv_stream_cb_info,
) -> c_int {
    // SAFETY: libmpv gives back what it was given with the scheme, and the address that it
    // opens.
    let (files, address) = unsafe { (&*files.cast::<Files>(), CStr::from_ptr(address)) };
    let file = files.at(&address.to_string_lossy());
    let Some(file) = file else {
        return mpv_error::LoadingFailed;
    };
    // SAFETY: libmpv has it filled here.
    let into = unsafe { &mut *into };
    into.cookie = Box::into_raw(Box::new(Open::new(file))).cast();
    into.read_fn = Some(read);
    into.seek_fn = Some(seek);
    into.size_fn = Some(size);
    into.close_fn = Some(close);
    into.cancel_fn = Some(cancel);
    0
}

/// # Safety
///
/// It is the cookie of a file that is not closed yet.
unsafe fn opened<'a>(cookie: *mut c_void) -> &'a Open {
    // SAFETY: as the caller promises.
    unsafe { &*cookie.cast() }
}

unsafe extern "C" fn read(cookie: *mut c_void, into: *mut c_char, count: u64) -> i64 {
    // SAFETY: libmpv only reads what is open.
    let open = unsafe { opened(cookie) };
    let count = usize::try_from(count).unwrap_or(usize::MAX);
    // SAFETY: libmpv gives this much room, which holds bytes already.
    let into = unsafe { slice::from_raw_parts_mut(into.cast::<u8>(), count) };
    open.read(into).map_or(-1, |count| count as i64)
}

unsafe extern "C" fn seek(cookie: *mut c_void, place: i64) -> i64 {
    // SAFETY: libmpv only reads what is open.
    let mut reading = lock(&unsafe { opened(cookie) }.reading);
    let Ok(to) = u64::try_from(place) else {
        return mpv_error::Generic.into();
    };
    if to != reading.place {
        reading.place = to;
        reading.answer = None;
        reading.piece = Bytes::default();
    }
    place
}

unsafe extern "C" fn size(cookie: *mut c_void) -> i64 {
    // SAFETY: libmpv only reads what is open.
    let size = unsafe { opened(cookie) }.size();
    let size = size.and_then(|it| i64::try_from(it).ok());
    size.unwrap_or(mpv_error::Unsupported.into())
}

unsafe extern "C" fn close(cookie: *mut c_void) {
    // SAFETY: it was a box, which libmpv closes once, after all the rest.
    drop(unsafe { Box::from_raw(cookie.cast::<Open>()) });
}

/// Another thread may be reading.
unsafe extern "C" fn cancel(cookie: *mut c_void) {
    // SAFETY: libmpv only cancels what is open.
    let open = unsafe { opened(cookie) };
    open.is_given_up.store(true, Ordering::Relaxed);
}

fn lock<T>(shared: &Mutex<T>) -> MutexGuard<'_, T> {
    shared.lock().unwrap_or_else(PoisonError::into_inner)
}
