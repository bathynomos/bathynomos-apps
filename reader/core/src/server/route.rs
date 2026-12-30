//! The way to a server that has two addresses: the one at home, and the one it has
//! from elsewhere. Only this module knows of the second: a server is asked, and all
//! that is kept of it is named, as if it were at home.

use std::io;
use std::net::{IpAddr, Ipv4Addr, UdpSocket};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, SystemTime};

use tracing::warn;
use ureq::http::{Request, Response, Uri};
use ureq::middleware::MiddlewareNext;
use ureq::{Agent, Body, Proxy, RequestExt, SendBody};

use super::{Account, Error, Kind, Site, config};

/// A server of the same network answers well before.
const HOME_WITHIN: Duration = Duration::from_secs(2);
const AWAY_WITHIN: Duration = Duration::from_secs(10);
/// How long a way is taken without another look, once it is not used any more. That
/// of home is quick to look at.
const HOME_FOR: Duration = Duration::from_secs(60);
const AWAY_FOR: Duration = Duration::from_secs(10 * 60);
/// How long a server that answers nowhere is let be: those who ask at once do not
/// each wait for it.
const NOWHERE_FOR: Duration = Duration::from_secs(5);
/// An address that is nobody's (RFC 5737).
const ELSEWHERE: (Ipv4Addr, u16) = (Ipv4Addr::new(192, 0, 2, 1), 9);

/// What this device goes through to reach some addresses, which it opens for as long
/// as it needs it.
pub trait Tunnel: Send + Sync {
    /// `None` for an address that is reached without it.
    fn open(&self, address: &str) -> io::Result<Option<Arc<dyn Passage>>>;
}

/// The tunnel may close once this is gone.
pub trait Passage: Send + Sync {
    /// The address of the HTTP proxy that leads there.
    fn proxy(&self) -> &str;
}

/// Which of its two addresses a server is reached at.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Home,
    Away,
}

/// The way to a server that has two addresses, for all that ask it something.
pub struct Route {
    kind: Kind,
    home: String,
    away: String,
    tunnel: Option<Arc<dyn Tunnel>>,
    /// Held while a way is looked for.
    taken: Mutex<Option<Taken>>,
    side: Mutex<Option<Side>>,
}

/// What came of the last look.
struct Taken {
    /// `None` when the server answered nowhere.
    way: Option<Way>,
    /// The address of this device then: another one tells another network.
    from: Option<IpAddr>,
    used: SystemTime,
    /// The server did not answer there since.
    is_doubted: bool,
}

#[derive(Clone)]
struct Way {
    side: Side,
    passage: Option<Arc<dyn Passage>>,
}

impl Way {
    fn proxy(&self) -> Result<Option<Proxy>, ureq::Error> {
        let passage = self.passage.as_ref();
        passage.map(|it| Proxy::new(it.proxy())).transpose()
    }
}

impl Taken {
    fn now(way: Option<Way>) -> Self {
        Self {
            way,
            from: here(),
            used: SystemTime::now(),
            is_doubted: false,
        }
    }

    fn is_sure(&self) -> bool {
        let lasts = match self.way.as_ref().map(|way| way.side) {
            Some(Side::Home) => HOME_FOR,
            Some(Side::Away) => AWAY_FOR,
            None => NOWHERE_FOR,
        };
        // The clock of the system goes on while the device sleeps.
        let is_recent = self.used.elapsed().is_ok_and(|since| since < lasts);
        !self.is_doubted && is_recent && self.from == here()
    }
}

/// The address of this device on its network, if it has one. Nothing is sent.
fn here() -> Option<IpAddr> {
    let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).ok()?;
    socket.connect(ELSEWHERE).ok()?;
    Some(socket.local_addr().ok()?.ip())
}

fn lock<T>(shared: &Mutex<T>) -> MutexGuard<'_, T> {
    shared.lock().unwrap_or_else(PoisonError::into_inner)
}

/// What asks without a key, through a passage if there is one.
pub(super) fn asker(
    redirects: u32,
    within: Option<Duration>,
    passage: Option<&dyn Passage>,
) -> Result<Agent, Error> {
    let mut config = config(redirects);
    if let Some(passage) = passage {
        config = config.proxy(Some(Proxy::new(passage.proxy())?));
    }
    if within.is_some() {
        config = config.timeout_connect(within).timeout_global(within);
    }
    Ok(config.build().into())
}

impl Route {
    /// The way to the server of this account, if it has two addresses.
    pub fn of(account: &Account, tunnel: Option<Arc<dyn Tunnel>>) -> Option<Arc<Self>> {
        Some(Arc::new(Self {
            kind: account.kind,
            home: account.address.clone(),
            away: account.away.clone()?,
            tunnel,
            taken: Mutex::default(),
            side: Mutex::default(),
        }))
    }

    /// Takes the way of the second address, without a look at the first.
    pub(super) fn leave_home(&self, passage: Option<Arc<dyn Passage>>) {
        let way = Way {
            side: Side::Away,
            passage,
        };
        *lock(&self.taken) = Some(Taken::now(Some(way)));
    }

    /// Where the server answered last. It does not wait.
    pub fn side(&self) -> Option<Side> {
        *lock(&self.side)
    }

    /// Asks the server wherever it is what it is asked at home.
    pub(super) fn agent(self: &Arc<Self>) -> Agent {
        let route = Arc::clone(self);
        let carry =
            move |request: Request<SendBody>, next: MiddlewareNext| route.carry(request, next);
        config(0).middleware(carry).build().into()
    }

    fn carry(
        &self,
        mut request: Request<SendBody>,
        next: MiddlewareNext,
    ) -> Result<Response<Body>, ureq::Error> {
        let way = self.take().ok_or(ureq::Error::ConnectionFailed)?;
        if way.side == Side::Away {
            *request.uri_mut() = self.moved(request.uri())?;
            if let Some(proxy) = way.proxy()? {
                let config = request.middleware_config();
                let config = config.ok_or(ureq::Error::ConnectionFailed)?;
                request = config.proxy(Some(proxy)).build();
            }
        }
        next.handle(request).inspect_err(|error| {
            // What stands before a server may answer that it is not there.
            let is_answer =
                matches!(error, ureq::Error::StatusCode(status) if !matches!(status, 502..=504));
            if !is_answer && let Some(taken) = &mut *lock(&self.taken) {
                taken.is_doubted = true;
            }
        })
    }

    /// What is at this address at home, away from it.
    fn moved(&self, uri: &Uri) -> Result<Uri, ureq::Error> {
        let uri = uri.to_string();
        let path = uri.strip_prefix(&self.home);
        let path = path.ok_or_else(|| ureq::Error::BadUri(uri.clone()))?;
        let moved = format!("{}{path}", self.away);
        moved.parse().map_err(|_| ureq::Error::BadUri(moved))
    }

    fn take(&self) -> Option<Way> {
        let mut taken = lock(&self.taken);
        if let Some(taken) = &mut *taken
            && taken.is_sure()
        {
            if taken.way.is_some() {
                taken.used = SystemTime::now();
            }
            return taken.way.clone();
        }
        let way = self.look();
        *lock(&self.side) = way.as_ref().map(|way| way.side);
        // The tunnel that was open until now is only let go here: it may serve again.
        *taken = Some(Taken::now(way.clone()));
        way
    }

    /// The key only goes where a server of this kind answered without it.
    fn look(&self) -> Option<Way> {
        if self.answers(&self.home, HOME_WITHIN, None) {
            return Some(Way {
                side: Side::Home,
                passage: None,
            });
        }
        let passage = open(self.tunnel.as_deref(), &self.away)
            .inspect_err(|error| warn!(%error, "the server is out of reach away from home"))
            .ok()?;
        let is_there = self.answers(&self.away, AWAY_WITHIN, passage.as_deref());
        is_there.then_some(Way {
            side: Side::Away,
            passage,
        })
    }

    fn answers(&self, address: &str, within: Duration, passage: Option<&dyn Passage>) -> bool {
        asker(0, Some(within), passage).is_ok_and(|agent| {
            let answer = self.kind.answers(&Site::asked_by(agent, address));
            matches!(answer, Ok(Some(_)))
        })
    }
}

/// What leads to this address, if it takes more than the network.
pub(super) fn open(
    tunnel: Option<&dyn Tunnel>,
    address: &str,
) -> io::Result<Option<Arc<dyn Passage>>> {
    tunnel.map_or(Ok(None), |tunnel| tunnel.open(address))
}
