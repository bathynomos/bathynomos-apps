//! The `Fling` QML type: the way of a view under a finger and after it, picture after
//! picture.

// The code that cxx-qt generates.
#![allow(unsafe_code)]

use std::pin::Pin;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use bathynomos_kit::fling::{Beat, Bounce, Fling, Side, Throw};
use cxx_qt::CxxQtType;

use crate::touch::ffi::refresh_rate;
use crate::touch::{clock, traced};

#[cxx_qt::bridge(namespace = "bathynomos::kit")]
pub mod ffi {
    extern "RustQt" {
        #[qobject]
        #[qml_element]
        type Fling = super::FlingRust;

        /// Whether something that starts at this speed goes on alone.
        #[qinvokable]
        fn start(self: Pin<&mut Fling>, speed: f64) -> bool;
        /// A finger touched the view, which may follow it: from now on, the pictures
        /// are counted, whatever moves the view.
        #[qinvokable]
        fn touch(self: Pin<&mut Fling>);
        /// The view follows that finger, on one side.
        #[qinvokable]
        fn follow(self: Pin<&mut Fling>, across: bool);
        /// The finger that the view followed has left it, which goes on alone. Not
        /// after one that was lost.
        #[qinvokable]
        fn leave(self: Pin<&mut Fling>) -> bool;
        /// It hits the end of the view: from now on, tells how far it pulls it.
        #[qinvokable]
        fn hit(self: Pin<&mut Fling>);
        /// A finger left the view so far past its end, which comes back as well.
        #[qinvokable]
        #[cxx_name = "comeBack"]
        fn come_back(self: Pin<&mut Fling>, from: f64);
        /// Where it is on the next picture, from where it started.
        #[qinvokable]
        fn next(self: Pin<&mut Fling>) -> f64;
        /// Where it is on the last one.
        #[qinvokable]
        fn now(self: &Fling) -> f64;
        #[qinvokable]
        #[cxx_name = "isOver"]
        fn is_over(self: &Fling) -> bool;
    }
}

/// How many pictures the screen showed a second when something last moved, if it was
/// more than it tells.
static RATE: Mutex<Option<f64>> = Mutex::new(None);

fn rate() -> MutexGuard<'static, Option<f64>> {
    RATE.lock().unwrap_or_else(PoisonError::into_inner)
}

#[derive(Default)]
pub struct FlingRust(Option<Moving>);

struct Moving {
    way: Way,
    /// When the pictures started to be counted, on the clock of the fingers.
    since: Duration,
    beat: Beat,
    /// The time of the last picture, on that clock.
    shown: Duration,
    place: f64,
}

enum Way {
    Waits {
        touch: u32,
    },
    Follows {
        /// Which finger it is, of those that touched the screen.
        touch: u32,
        side: Side,
        /// That of the finger at the last picture.
        silence: f64,
    },
    /// With where the finger had touched the screen.
    Thrown(Throw, f64),
    Alone(Fling, Duration),
    Back(Bounce, Duration),
}

impl Moving {
    fn new(way: impl FnOnce(Duration) -> Way) -> Self {
        let since = clock();
        Self {
            way: way(since),
            since,
            beat: Beat::new(refresh_rate(), *rate()),
            shown: since,
            place: 0.0,
        }
    }

    fn turn(&mut self, way: Way) {
        self.way = way;
        self.look();
    }

    /// Finds where it is on the last picture.
    fn look(&mut self) {
        match &mut self.way {
            Way::Waits { .. } => {}
            Way::Follows {
                touch,
                side,
                silence,
            } => {
                let traced = traced();
                // It may have left already, and another one come.
                if traced.touches == *touch
                    && let Some(place) = traced.finger.place(self.shown)
                {
                    self.place = side.of(place) - side.of(traced.pressed);
                    *silence = traced.finger.silence(self.shown);
                }
            }
            Way::Thrown(way, from) => self.place = way.place(self.shown) - *from,
            Way::Alone(way, from) => self.place = way.place(self.shown.saturating_sub(*from)),
            Way::Back(way, from) => self.place = way.place(self.shown.saturating_sub(*from)),
        }
    }
}

impl ffi::Fling {
    pub fn start(mut self: Pin<&mut Self>, speed: f64) -> bool {
        self.as_mut().rust_mut().0 =
            Fling::new(speed).map(|way| Moving::new(|now| Way::Alone(way, now)));
        self.0.is_some()
    }

    pub fn touch(mut self: Pin<&mut Self>) {
        let touch = traced().touches;
        self.as_mut().rust_mut().0 = Some(Moving::new(|_| Way::Waits { touch }));
    }

    pub fn follow(mut self: Pin<&mut Self>, across: bool) {
        if let Some(moving) = &mut self.as_mut().rust_mut().0
            && let Way::Waits { touch } = moving.way
        {
            moving.turn(Way::Follows {
                touch,
                side: Side { across },
                silence: 0.0,
            });
        }
    }

    pub fn leave(mut self: Pin<&mut Self>) -> bool {
        if let Some(moving) = &mut self.as_mut().rust_mut().0
            && let Way::Follows {
                touch,
                side,
                silence,
            } = moving.way
        {
            let traced = traced();
            if traced.touches == touch
                && let Some(way) = Throw::new(
                    traced.finger.clone(),
                    side,
                    traced.speed,
                    moving.shown,
                    silence,
                )
            {
                #[cfg(target_os = "android")]
                crate::measure::note(format_args!(
                    "leave {:.0} {:.0}",
                    traced.speed.x, traced.speed.y
                ));
                moving.way = Way::Thrown(way, side.of(traced.pressed));
                return true;
            }
        }
        false
    }

    pub fn hit(mut self: Pin<&mut Self>) {
        if let Some(moving) = &mut self.as_mut().rust_mut().0
            && let Way::Thrown(way, _) = &moving.way
        {
            let bounce = Bounce::new(0.0, way.speed(moving.shown));
            moving.turn(Way::Back(bounce, moving.shown));
        }
    }

    pub fn come_back(mut self: Pin<&mut Self>, from: f64) {
        if let Some(moving) = &mut self.as_mut().rust_mut().0 {
            moving.turn(Way::Back(Bounce::new(from, 0.0), moving.shown));
        }
    }

    pub fn next(mut self: Pin<&mut Self>) -> f64 {
        if let Some(moving) = &mut self.as_mut().rust_mut().0 {
            let now = clock().saturating_sub(moving.since);
            let picture = match moving.way {
                Way::Waits { .. } | Way::Follows { .. } => moving.beat.follow(now),
                Way::Thrown(..) | Way::Alone(..) | Way::Back(..) => moving.beat.next(now),
            };
            moving.shown = moving.since + picture;
            if let Some(told) = moving.beat.faster_rate() {
                *rate() = Some(told);
            }
            moving.look();
            #[cfg(target_os = "android")]
            crate::measure::note(format_args!(
                "next {:.2} {:.2}",
                moving.shown.as_secs_f64() * 1000.0,
                moving.place
            ));
        }
        self.now()
    }

    pub fn now(&self) -> f64 {
        self.0.as_ref().map_or(0.0, |moving| moving.place)
    }

    pub fn is_over(&self) -> bool {
        self.0.as_ref().is_none_or(|moving| match &moving.way {
            Way::Waits { .. } | Way::Follows { .. } => false,
            Way::Thrown(way, _) => way.is_over(moving.shown),
            Way::Alone(way, from) => way.is_over(moving.shown.saturating_sub(*from)),
            Way::Back(way, from) => way.is_over(moving.shown.saturating_sub(*from)),
        })
    }
}
