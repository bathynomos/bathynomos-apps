//! The `Touch` QML singleton: whether the application is used by touch, and how
//! the finger goes. Then nothing shows the focus, nor what the buttons do.

// The code that cxx-qt generates, and the call of Android.
#![allow(unsafe_code)]

use std::pin::Pin;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{LazyLock, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use bathynomos_kit::fling::{Beat, Finger, Point};
use cxx_qt::{CxxQtThread, Threading};
use cxx_qt_lib::QPointF;

#[cxx_qt::bridge(namespace = "bathynomos::kit")]
pub mod ffi {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qpointf.h");
        #[namespace = ""]
        type QPointF = cxx_qt_lib::QPointF;
        #[namespace = ""]
        type QQuickItem;

        include!("bathynomos-kit-ui/touch.h");
        #[cxx_name = "tellPresses"]
        fn tell_presses(touch: Pin<&mut Touch>);
        /// Null when no view takes the finger any more.
        ///
        /// # Safety
        ///
        /// The view is alive, or null.
        #[cxx_name = "takeFinger"]
        unsafe fn take_finger(view: *mut QQuickItem);
        #[cxx_name = "isTaken"]
        fn is_taken() -> bool;
    }

    extern "RustQt" {
        #[qobject]
        #[qml_element]
        #[qml_singleton]
        #[qproperty(bool, used, READ, NOTIFY)]
        #[qproperty(bool, types_on_system, cxx_name = "typesOnSystem", READ = types_on_system, NOTIFY = used_changed)]
        type Touch = super::TouchRust;

        /// Whether a finger types with the keyboard of the system, rather than
        /// with that of BathynomOS.
        #[cxx_name = "typesOnSystem"]
        fn types_on_system(self: &Touch) -> bool;

        /// A finger or a mouse presses the window there, which nothing in it knows
        /// yet.
        #[qsignal]
        fn pressed(self: Pin<&mut Touch>, x: f64, y: f64);
        /// Whether the last of them was a finger.
        #[qinvokable]
        #[cxx_name = "isFinger"]
        fn is_finger(self: &Touch) -> bool;
        /// The view that starts to be dragged takes the finger, unless another one
        /// has it. Until another finger comes, or this one leaves the screen, the
        /// window does not hear where it goes: the view asks at each picture.
        ///
        /// # Safety
        ///
        /// QML gives a view that is alive.
        #[qinvokable]
        unsafe fn follow(self: Pin<&mut Touch>, view: *mut QQuickItem) -> bool;
        /// The window hears the finger again.
        #[qinvokable]
        #[cxx_name = "letGo"]
        fn let_go(self: &Touch);
        #[qinvokable]
        #[cxx_name = "isFollowed"]
        fn is_followed(self: &Touch) -> bool;
        /// How far the finger is from where it touched the screen: on the next
        /// picture, for one that is followed.
        #[qinvokable]
        fn travel(self: Pin<&mut Touch>) -> QPointF;
        /// How fast the finger left the screen, a second: nothing while it is there.
        #[qinvokable]
        fn speed(self: &Touch) -> QPointF;
    }

    /// What a finger does. The numbers are those of `BathynomosActivity.java`.
    #[repr(i32)]
    enum Step {
        Press = 0,
        Go = 1,
        Release = 2,
        /// Another one came beside it, or something else took it.
        Lose = 3,
    }

    impl cxx_qt::Threading for Touch {}
    impl cxx_qt::Initialize for Touch {}

    extern "Rust" {
        #[cxx_name = "setTouched"]
        fn set_touched(is_touched: bool);
        #[cxx_name = "traceFinger"]
        fn trace_finger(step: Step, milliseconds: f64, x: f64, y: f64);
        #[cxx_name = "tellPress"]
        fn tell_press(is_finger: bool);
        #[cxx_name = "tellTravel"]
        fn tell_travel(x: f64, y: f64);
        #[cxx_name = "tellRelease"]
        fn tell_release(is_lost: bool);
    }
}

static USED: AtomicBool = AtomicBool::new(false);
/// The finger that is on the screen, and the speed of the last one that left it. On
/// Android, both are ahead of what the window knows.
static TRACED: Mutex<Traced> = Mutex::new(Traced {
    finger: Finger::new(),
    touches: 0,
    pressed: Point { x: 0.0, y: 0.0 },
    speed: Point { x: 0.0, y: 0.0 },
});
/// The start of the times when a finger is told and drawn.
static START: LazyLock<Instant> = LazyLock::new(Instant::now);
/// What the window knows.
static HELD: Mutex<Held> = Mutex::new(Held {
    is_finger: false,
    travel: Point { x: 0.0, y: 0.0 },
    speed: Point { x: 0.0, y: 0.0 },
});
/// The singleton of the view, once it has asked for it.
static VIEW: Mutex<Option<CxxQtThread<ffi::Touch>>> = Mutex::new(None);

struct Traced {
    finger: Finger,
    /// How many times one touched the screen.
    touches: u32,
    /// Where this one did.
    pressed: Point,
    speed: Point,
}

#[derive(Default)]
struct Held {
    is_finger: bool,
    travel: Point,
    speed: Point,
}

#[derive(Default)]
pub struct TouchRust {
    used: bool,
    followed: Option<Followed>,
}

/// The finger that a view follows.
struct Followed {
    /// Which one it is, of those that touched the screen.
    touch: u32,
    since: Instant,
    beat: Beat,
}

impl cxx_qt::Initialize for ffi::Touch {
    fn initialize(mut self: Pin<&mut Self>) {
        ffi::tell_presses(self.as_mut());
        *VIEW.lock().unwrap_or_else(PoisonError::into_inner) = Some(self.qt_thread());
        self.refresh();
    }
}

impl ffi::Touch {
    pub fn types_on_system(&self) -> bool {
        self.used && cfg!(target_os = "android")
    }

    pub fn is_finger(&self) -> bool {
        held().is_finger
    }

    /// # Safety
    ///
    /// The view is alive.
    pub unsafe fn follow(mut self: Pin<&mut Self>, view: *mut ffi::QQuickItem) -> bool {
        use cxx_qt::CxxQtType;

        if ffi::is_taken() {
            return false;
        }
        self.as_mut().rust_mut().followed = Some(Followed {
            touch: traced().touches,
            since: Instant::now(),
            beat: Beat::default(),
        });
        // SAFETY: that of this function.
        unsafe { ffi::take_finger(view) };
        true
    }

    pub fn let_go(&self) {
        let_go();
    }

    pub fn is_followed(&self) -> bool {
        ffi::is_taken()
    }

    pub fn travel(mut self: Pin<&mut Self>) -> QPointF {
        use cxx_qt::CxxQtType;

        if ffi::is_taken()
            && let Some(followed) = &mut self.as_mut().rust_mut().followed
        {
            let picture = followed.since.duration_since(*START)
                + followed.beat.next(followed.since.elapsed());
            let traced = traced();
            // It may have left already, and another one come.
            if traced.touches == followed.touch
                && let Some(place) = traced.finger.place(picture)
            {
                held().travel = Point {
                    x: place.x - traced.pressed.x,
                    y: place.y - traced.pressed.y,
                };
            }
        }
        let Point { x, y } = held().travel;
        QPointF::new(x, y)
    }

    pub fn speed(&self) -> QPointF {
        let Point { x, y } = held().speed;
        QPointF::new(x, y)
    }

    fn refresh(mut self: Pin<&mut Self>) {
        use cxx_qt::CxxQtType;

        let is_used = is_used();
        if self.used != is_used {
            self.as_mut().rust_mut().used = is_used;
            self.used_changed();
        }
    }
}

/// Whether the last thing the application heard was a finger.
pub fn is_used() -> bool {
    USED.load(Ordering::Relaxed)
}

/// A finger touched the window, or else a button was pressed. From any thread.
pub fn set_touched(is_touched: bool) {
    if USED.swap(is_touched, Ordering::Relaxed) == is_touched {
        return;
    }
    let view = VIEW.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(view) = &*view {
        // Nothing shows it once the view is closed.
        let _ = view.queue(ffi::Touch::refresh);
    }
}

fn traced() -> MutexGuard<'static, Traced> {
    TRACED.lock().unwrap_or_else(PoisonError::into_inner)
}

fn held() -> MutexGuard<'static, Held> {
    HELD.lock().unwrap_or_else(PoisonError::into_inner)
}

fn let_go() {
    // SAFETY: there is no view.
    unsafe { ffi::take_finger(std::ptr::null_mut()) };
}

fn tell_press(is_finger: bool) {
    let_go();
    *held() = Held {
        is_finger,
        ..Held::default()
    };
}

fn tell_travel(x: f64, y: f64) {
    held().travel = Point { x, y };
}

fn tell_release(is_lost: bool) {
    let_go();
    let speed = if is_lost {
        Point::default()
    } else {
        traced().speed
    };
    held().speed = speed;
}

/// What the finger does and when, from any start and any thread.
fn trace_finger(step: ffi::Step, milliseconds: f64, x: f64, y: f64) {
    let at = Duration::try_from_secs_f64(milliseconds / 1000.0).unwrap_or_default();
    let place = Point { x, y };
    let told = START.elapsed();
    let mut traced = traced();
    match step {
        ffi::Step::Press => {
            traced.finger.press(at, told, place);
            traced.touches = traced.touches.wrapping_add(1);
            traced.pressed = place;
        }
        ffi::Step::Go => traced.finger.go(at, told, place),
        ffi::Step::Release => traced.speed = traced.finger.release(at),
        _ => traced.finger.lose(),
    }
}

/// `BathynomosActivity.trace`: Android tells when the finger was there, and Qt only
/// when it heard of it.
// SAFETY: the name that the Java virtual machine gives to that method alone.
#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
extern "system" fn Java_io_github_bathynomos_kit_BathynomosActivity_trace(
    _: *mut std::ffi::c_void,
    _: *mut std::ffi::c_void,
    step: i32,
    milliseconds: f64,
    x: f32,
    y: f32,
) {
    trace_finger(ffi::Step { repr: step }, milliseconds, x.into(), y.into());
}
