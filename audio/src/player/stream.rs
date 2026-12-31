//! Has libmpv read the files that a server only gives in parts, to who shows their key.

#![allow(unsafe_code)]

use std::collections::HashMap;
use std::ffi::{CStr, c_char, c_int, c_void};
use std::io::{self, Read};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};
use std::{slice, thread};

use bathynomos_kit::http;
use libmpv2::{Mpv, mpv_error};
use libmpv2_sys as sys;
use tracing::warn;

use crate::server::{Error, Server};

const SCHEME: &CStr = c"parts";
/// In bytes. An answer that waits for a listener who is slower would be cut.
const PART: u64 = 4 << 20;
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
    size: u64,
    version: Option<String>,
    /// What the server gives from there on, until the end of a part.
    content: Option<Box<dyn Read + Send>>,
}

impl Open {
    fn new((server, song): File) -> Option<Self> {
        let open = Self {
            reading: Mutex::new(Reading {
                server,
                song,
                place: 0,
                size: 0,
                version: None,
                content: None,
            }),
            is_given_up: AtomicBool::new(false),
        };
        open.persist(Reading::ask)?;
        Some(open)
    }

    /// `None` when it cannot be read.
    fn read(&self, into: &mut [u8]) -> Option<usize> {
        self.persist(|reading| reading.read(into))
    }

    /// Tries until it is done, as long as the server may come back.
    fn persist<T>(&self, mut attempt: impl FnMut(&mut Reading) -> Result<T, Error>) -> Option<T> {
        let mut reading = lock(&self.reading);
        let since = Instant::now();
        while !self.is_given_up.load(Ordering::Relaxed) {
            match attempt(&mut reading) {
                Ok(done) => return Some(done),
                Err(Error::Http(error)) if error.is_absence() && since.elapsed() < PATIENCE => {
                    reading.content = None;
                    self.rest();
                }
                Err(error) => {
                    warn!(%error, "a file of a server is not read");
                    return None;
                }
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
    /// Asks for what comes next.
    fn ask(&mut self) -> Result<(), Error> {
        let version = self.version.as_deref();
        let part = self.server.part(&self.song, self.place, PART, version)?;
        // The file is not the one that was begun.
        if part.start != self.place {
            return Err(http::Error::Missing.into());
        }
        self.size = part.size;
        self.version = part.version;
        self.content = Some(part.content);
        Ok(())
    }

    /// Nothing at the end of the file.
    fn read(&mut self, into: &mut [u8]) -> Result<usize, Error> {
        while self.place < self.size && !into.is_empty() {
            let Some(content) = &mut self.content else {
                self.ask()?;
                continue;
            };
            match content.read(into) {
                Ok(0) => self.content = None,
                Ok(count) => {
                    self.place += count as u64;
                    return Ok(count);
                }
                Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
                Err(error) => return Err(http::Error::from(ureq::Error::Io(error)).into()),
            }
        }
        Ok(0)
    }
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
    let Some(open) = file.and_then(Open::new) else {
        return mpv_error::LoadingFailed;
    };
    // SAFETY: libmpv has it filled here.
    let into = unsafe { &mut *into };
    into.cookie = Box::into_raw(Box::new(open)).cast();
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
        reading.content = None;
    }
    place
}

unsafe extern "C" fn size(cookie: *mut c_void) -> i64 {
    // SAFETY: libmpv only reads what is open.
    let size = lock(&unsafe { opened(cookie) }.reading).size;
    i64::try_from(size).unwrap_or(mpv_error::Unsupported.into())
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
