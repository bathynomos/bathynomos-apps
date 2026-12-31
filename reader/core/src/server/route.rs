//! The way to a server that has two addresses, the one at home and the one it has from
//! elsewhere, or only the latter. A server is asked, and all that is kept of it is named,
//! as if it were always where the reader first signed in: only this module knows better.

use std::io::{self, Read};
use std::net::{IpAddr, Ipv4Addr, UdpSocket};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, SystemTime};

use serde::{Deserialize, Serialize};
use tracing::warn;
use ureq::http::{Request, Response, Uri};
use ureq::middleware::MiddlewareNext;
use ureq::{Agent, Body, Proxy, RequestExt, SendBody};

use super::router::{is_behind, routers};
use super::{Error, Found, Guest, Kind, Site, config, is_page, leads_elsewhere};

/// A server of the same network, which is awake, answers well before.
const HOME_WITHIN: Duration = Duration::from_secs(2);
const WAKES_WITHIN: Duration = Duration::from_secs(10);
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

/// The tunnel may close once this is gone: what still comes through it is cut, as
/// when a device goes from one network to another.
pub trait Passage: Send + Sync {
    /// The address of the HTTP proxy that leads there.
    fn proxy(&self) -> &str;

    /// It does not close by itself while this is held, but may after a while without:
    /// this is then `None`, and the tunnel is asked for another.
    fn hold(&self) -> Option<Hold>;
}

pub type Hold = Box<dyn Send + Sync>;

/// What an answer says, as it comes through a passage.
struct Through<R> {
    content: R,
    _hold: Hold,
}

impl<R: Read> Read for Through<R> {
    fn read(&mut self, into: &mut [u8]) -> io::Result<usize> {
        self.content.read(into)
    }
}

/// Where the reader is when a server is at one of its addresses.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Side {
    #[default]
    Home,
    Away,
}

impl Side {
    pub fn other(self) -> Self {
        match self {
            Self::Home => Self::Away,
            Self::Away => Self::Home,
        }
    }
}

/// The way to a server that is not only at home, for all that ask it something.
pub struct Route {
    kind: Kind,
    /// Where all that is asked is asked.
    asked: String,
    home: Option<String>,
    away: Option<String>,
    /// That of home, where the system tells it: a recent Android does not.
    router: Option<String>,
    tunnel: Option<Arc<dyn Tunnel>>,
    guest: Option<Arc<dyn Guest>>,
    /// Held while a way is looked for.
    taken: Mutex<Option<Taken>>,
    side: Mutex<Option<Side>>,
}

/// What came of the last look.
struct Taken {
    /// Tells it from the others: who took an older way says nothing of this one.
    look: u64,
    /// `None` when the server answered nowhere.
    way: Option<Way>,
    from: Here,
    used: SystemTime,
    /// The server did not answer there since.
    is_doubted: bool,
}

/// What tells the network where this device is: its address there, and the routers.
type Here = (Option<IpAddr>, Vec<String>);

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
    fn now(look: u64, way: Option<Way>, from: Here) -> Self {
        Self {
            look,
            way,
            from,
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

/// Nothing is sent.
fn here() -> Here {
    let address = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).and_then(|socket| {
        socket.connect(ELSEWHERE)?;
        socket.local_addr()
    });
    (address.ok().map(|address| address.ip()), routers())
}

fn lock<T>(shared: &Mutex<T>) -> MutexGuard<'_, T> {
    shared.lock().unwrap_or_else(PoisonError::into_inner)
}

/// What asks without a key, through a passage if there is one.
pub(super) fn looker(
    redirects: u32,
    within: Option<Duration>,
    passage: Option<&dyn Passage>,
) -> Result<Agent, Error> {
    let mut config = config(redirects);
    if let Some(passage) = passage {
        config = config.proxy(Some(Proxy::new(passage.proxy())?));
    }
    if within.is_some() {
        config = config.timeout_global(within);
    }
    Ok(config.build().into())
}

/// How a server is asked.
pub(crate) enum Path {
    /// By this way.
    Route(Arc<Route>),
    /// At its first address, the only one that it has.
    Straight,
    /// Not at all: the reader left it.
    Nowhere,
}

/// Asks a server by the path that it has at the time.
pub(crate) fn agent_of(path: impl Fn() -> Path + Send + Sync + 'static) -> Agent {
    let carry = move |request: Request<SendBody>, next: MiddlewareNext| match path() {
        Path::Route(route) => route.carry(request, next),
        Path::Straight => next.handle(request),
        Path::Nowhere => Err(ureq::Error::ConnectionFailed),
    };
    config(0).middleware(carry).build().into()
}

impl Route {
    /// The way to this server, unless it is only at home.
    pub fn to(
        server: &Found,
        tunnel: Option<Arc<dyn Tunnel>>,
        guest: Option<Arc<dyn Guest>>,
    ) -> Option<Arc<Self>> {
        let at = |side| server.at(side).map(str::to_owned);
        let (home, away) = (at(Side::Home), at(Side::Away));
        away.is_some().then(|| {
            Arc::new(Self {
                kind: server.kind,
                asked: server.address.clone(),
                home,
                away,
                router: server.router.clone(),
                tunnel,
                guest,
                taken: Mutex::default(),
                side: Mutex::default(),
            })
        })
    }

    /// The way of this side, whatever the other is.
    pub(super) fn only(server: &Found, side: Side, passage: Option<Arc<dyn Passage>>) -> Arc<Self> {
        let at = |wanted| server.at(wanted).filter(|_| wanted == side);
        Arc::new(Self {
            kind: server.kind,
            asked: server.address.clone(),
            home: at(Side::Home).map(str::to_owned),
            away: at(Side::Away).map(str::to_owned),
            router: None,
            tunnel: None,
            guest: None,
            taken: Mutex::new(Some(Taken::now(0, Some(Way { side, passage }), here()))),
            side: Mutex::default(),
        })
    }

    /// Where the server answered when it was last looked for, if it did. It does not
    /// wait for a look.
    pub fn side(&self) -> Option<Side> {
        *lock(&self.side)
    }

    /// Asks the server wherever it is what it is asked at its first address.
    pub(super) fn agent(self: &Arc<Self>) -> Agent {
        let route = Arc::clone(self);
        agent_of(move || Path::Route(Arc::clone(&route)))
    }

    fn carry(
        &self,
        mut request: Request<SendBody>,
        next: MiddlewareNext,
    ) -> Result<Response<Body>, ureq::Error> {
        let (look, way, hold) = self.enter().ok_or(ureq::Error::ConnectionFailed)?;
        *request.uri_mut() = self.moved(request.uri(), way.side)?;
        if let Some(proxy) = way.proxy()? {
            let config = request.middleware_config();
            let config = config.ok_or(ureq::Error::ConnectionFailed)?;
            request = config.proxy(Some(proxy)).build();
        }
        let answer = next.handle(request);
        let is_there = match &answer {
            Ok(answer) => !leads_elsewhere(answer) && !is_page(answer),
            // What stands before a server may answer that it is not there.
            Err(ureq::Error::StatusCode(status)) => !matches!(status, 502..=504),
            Err(_) => false,
        };
        if !is_there {
            self.doubt(look);
        }
        let Some(hold) = hold else {
            return answer;
        };
        Ok(answer?.map(|body| {
            Body::builder().reader(Through {
                content: body.into_reader(),
                _hold: hold,
            })
        }))
    }

    fn doubt(&self, look: u64) {
        let mut taken = lock(&self.taken);
        if let Some(taken) = taken.as_mut().filter(|taken| taken.look == look) {
            taken.is_doubted = true;
        }
    }

    /// Where what is asked is on this side.
    fn moved(&self, uri: &Uri, side: Side) -> Result<Uri, ureq::Error> {
        let to = match side {
            Side::Home => &self.home,
            Side::Away => &self.away,
        };
        let uri = uri.to_string();
        let path = uri.strip_prefix(&self.asked).zip(to.as_ref());
        let (path, to) = path.ok_or_else(|| ureq::Error::BadUri(uri.clone()))?;
        let moved = format!("{to}{path}");
        moved.parse().map_err(|_| ureq::Error::BadUri(moved))
    }

    /// A way that stays open while what it gives is held, and the look that found it.
    fn enter(&self) -> Option<(u64, Way, Option<Hold>)> {
        let (look, way) = self.take()?;
        let Some(passage) = &way.passage else {
            return Some((look, way, None));
        };
        if let Some(hold) = passage.hold() {
            return Some((look, way, Some(hold)));
        }
        self.doubt(look);
        let (look, way) = self.take()?;
        let hold = match &way.passage {
            Some(passage) => Some(passage.hold()?),
            None => None,
        };
        Some((look, way, hold))
    }

    /// A way, and the look that found it.
    fn take(&self) -> Option<(u64, Way)> {
        let mut taken = lock(&self.taken);
        if let Some(taken) = &mut *taken
            && taken.is_sure()
        {
            if taken.way.is_some() {
                taken.used = SystemTime::now();
            }
            return Some((taken.look, taken.way.clone()?));
        }
        let look = taken.as_ref().map_or(0, |taken| taken.look + 1);
        // Before the look: the device may go to another network meanwhile.
        let from = here();
        let way = self.look();
        *lock(&self.side) = way.as_ref().map(|way| way.side);
        // The tunnel that was open until now is only let go here: it may serve again.
        *taken = Some(Taken::now(look, way.clone(), from));
        Some((look, way?))
    }

    /// The key only goes where a server of this kind answered without it, and never to
    /// the address of home behind another router: that network may have a server there.
    fn look(&self) -> Option<Way> {
        let is_elsewhere = self.router.as_deref().is_some_and(|it| !is_behind(it));
        let home = self.home.as_ref().filter(|_| !is_elsewhere);
        let at_home = |within| {
            let home = home?;
            self.answers(home, within, None).then_some(Way {
                side: Side::Home,
                passage: None,
            })
        };
        // A server that wakes up at home takes longer than one that is there.
        at_home(HOME_WITHIN)
            .or_else(|| self.look_away())
            .or_else(|| at_home(WAKES_WITHIN))
    }

    fn look_away(&self) -> Option<Way> {
        let away = self.away.as_ref()?;
        let passage = open(self.tunnel.as_deref(), away)
            .inspect_err(|error| warn!(%error, "the server is out of reach away from home"))
            .ok()?;
        let is_there = self.answers(away, WAKES_WITHIN, passage.as_deref());
        is_there.then_some(Way {
            side: Side::Away,
            passage,
        })
    }

    fn answers(&self, address: &str, within: Duration, passage: Option<&dyn Passage>) -> bool {
        let _hold = passage.map(Passage::hold);
        looker(0, Some(within), passage).is_ok_and(|agent| {
            let site = Site::asked_by(agent, address);
            let answer = self.kind.answers(&site, self.guest.as_deref());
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

#[cfg(test)]
mod tests {
    use std::io::{BufRead as _, BufReader, Write as _};
    use std::net::TcpListener;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    use std::thread;

    use super::*;

    const AWAY: &str = "http://comics.away:25600";

    #[derive(Default)]
    struct Door {
        proxy: String,
        is_closed: AtomicBool,
        held: Arc<()>,
    }

    impl Passage for Door {
        fn proxy(&self) -> &str {
            &self.proxy
        }

        fn hold(&self) -> Option<Hold> {
            let is_open = !self.is_closed.load(Ordering::Relaxed);
            is_open.then(|| Box::new(Arc::clone(&self.held)) as Hold)
        }
    }

    struct Doors {
        last: Mutex<Arc<Door>>,
        opened: AtomicUsize,
    }

    impl Tunnel for Doors {
        fn open(&self, _: &str) -> io::Result<Option<Arc<dyn Passage>>> {
            let mut last = lock(&self.last);
            *last = Arc::new(Door {
                proxy: last.proxy.clone(),
                ..Door::default()
            });
            self.opened.fetch_add(1, Ordering::Relaxed);
            Ok(Some(Arc::clone(&*last) as Arc<dyn Passage>))
        }
    }

    /// A Komga that anyone enters, behind a proxy.
    fn proxied() -> io::Result<String> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
        let proxy = format!("http://{}", listener.local_addr()?);
        thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let lines = BufReader::new(&stream).lines().map_while(Result::ok);
                lines.take_while(|line| !line.is_empty()).for_each(drop);
                let body = r#"{"isClaimed":true}"#;
                // Who asked may have left.
                let _ = write!(
                    &stream,
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\n\
                     Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
            }
        });
        Ok(proxy)
    }

    #[test]
    fn a_passage_is_held_until_an_answer_is_read_and_another_opens_once_it_has_closed()
    -> Result<(), Box<dyn std::error::Error>> {
        let door = Arc::new(Door {
            proxy: proxied()?,
            ..Door::default()
        });
        let doors = Arc::new(Doors {
            last: Mutex::new(door),
            opened: AtomicUsize::default(),
        });
        let server = Found {
            kind: Kind::Komga,
            address: AWAY.to_owned(),
            side: Side::Away,
            other: None,
            router: None,
            is_open: false,
        };
        let tunnel = Arc::clone(&doors) as Arc<dyn Tunnel>;
        let agent = Route::to(&server, Some(tunnel), None)
            .ok_or("no way")?
            .agent();
        let holders = || Arc::strong_count(&lock(&doors.last).held) - 1;

        let answer = agent.get(format!("{AWAY}/file")).call()?;
        assert_eq!(holders(), 1);
        let mut body = answer.into_body();
        assert_eq!(body.read_to_string()?, r#"{"isClaimed":true}"#);
        drop(body);
        assert_eq!(holders(), 0);
        agent.get(format!("{AWAY}/file")).call()?;
        assert_eq!(doors.opened.load(Ordering::Relaxed), 1);

        lock(&doors.last).is_closed.store(true, Ordering::Relaxed);
        agent.get(format!("{AWAY}/file")).call()?;
        assert_eq!(doors.opened.load(Ordering::Relaxed), 2);
        Ok(())
    }

    #[test]
    fn a_server_that_is_only_at_home_is_asked_where_it_is() -> Result<(), Box<dyn std::error::Error>>
    {
        let answer = agent_of(|| Path::Straight)
            .get(format!("{}/file", proxied()?))
            .call()?;
        assert_eq!(answer.status(), 200);
        Ok(())
    }

    #[test]
    fn a_server_that_was_left_is_not_asked() -> io::Result<()> {
        let asked = agent_of(|| Path::Nowhere).get(proxied()?).call();
        assert!(matches!(asked, Err(ureq::Error::ConnectionFailed)));
        Ok(())
    }

    #[test]
    fn a_way_is_not_doubted_for_what_an_older_one_did() -> Result<(), &'static str> {
        let server = Found {
            kind: Kind::Komga,
            address: "http://home".to_owned(),
            side: Side::Home,
            other: Some("http://away".to_owned()),
            router: None,
            is_open: false,
        };
        let route = Route::to(&server, None, None).ok_or("no way")?;
        let way = Way {
            side: Side::Home,
            passage: None,
        };
        *lock(&route.taken) = Some(Taken::now(2, Some(way), here()));
        let is_sure = || lock(&route.taken).as_ref().is_some_and(Taken::is_sure);
        route.doubt(1);
        assert!(is_sure());
        route.doubt(2);
        assert!(!is_sure());
        Ok(())
    }
}
