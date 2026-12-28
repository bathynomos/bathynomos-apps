//! How a view follows a finger, and goes on after it, as in the applications of
//! Android.
//!
//! Speeds and distances are in logical pixels: 160 to an inch.

use std::collections::VecDeque;
use std::time::Duration;

/// What tells how fast the finger goes, as `VelocityTracker` of Android.
const HORIZON: Duration = Duration::from_millis(100);
const MOST_SAMPLES: usize = 20;
/// A finger that tells nothing for so long has stopped.
const STOPPED: Duration = Duration::from_millis(40);

/// How long before a picture its finger is taken: long enough for the screen to have
/// told where it was, on both sides of that time.
const BEHIND: Duration = Duration::from_millis(10);

/// The speeds that throw something, a second.
const LEAST_SPEED: f64 = 50.0;
const TOP_SPEED: f64 = 8000.0;

/// From `OverScroller` of Android: what its view weighs and rubs.
const REACH: f64 = 0.015 * 9.806_65 * 39.37 * 160.0 * 0.84;
/// Where the braking changes, on its curve.
const INFLEXION: f64 = 0.35;
const START_TENSION: f64 = 0.5;
const END_TENSION: f64 = 1.0;

/// How fast the edge that was hit comes back, from `EdgeEffect` of Android.
const STIFFNESS: f64 = 24.66;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Point {
    pub x: f64,
    pub y: f64,
}

/// Where a finger that is on the screen went.
#[derive(Clone, Debug, Default)]
pub struct Finger {
    /// With the time of each, from any start.
    samples: VecDeque<(Duration, Point)>,
    /// How late each is told, at least, in seconds.
    late: f64,
    /// Until the next one touches the screen.
    is_lost: bool,
}

impl Finger {
    pub const fn new() -> Self {
        Self {
            samples: VecDeque::new(),
            late: 0.0,
            is_lost: false,
        }
    }

    /// `told` is when the application heard it, from a start of its own.
    pub fn press(&mut self, at: Duration, told: Duration, place: Point) {
        self.is_lost = false;
        self.late = lateness(at, told);
        self.samples.clear();
        self.samples.push_back((at, place));
    }

    /// Another one came beside it, or something else took it: it throws nothing.
    pub fn lose(&mut self) {
        self.samples.clear();
        self.is_lost = true;
    }

    pub fn go(&mut self, at: Duration, told: Duration, place: Point) {
        if self.is_lost {
            return;
        }
        self.late = self.late.min(lateness(at, told));
        if self.has_stopped(at) {
            self.samples.clear();
        }
        if self.samples.len() == MOST_SAMPLES {
            self.samples.pop_front();
        }
        self.samples.push_back((at, place));
    }

    /// Where it was for the picture of that time, on the clock of the application:
    /// screens tell it neither as often as they are drawn, nor at the same times.
    pub fn place(&self, picture: Duration) -> Option<Point> {
        self.place_at(self.moment(picture))
    }

    /// Whether it tells nothing until the next one touches the screen.
    pub fn is_lost(&self) -> bool {
        self.is_lost
    }

    /// How long the finger had not been told, for the picture of that time, in
    /// seconds: that one shows it where it last was.
    pub fn silence(&self, picture: Duration) -> f64 {
        self.samples.back().map_or(0.0, |&(last, _)| {
            (self.moment(picture) - last.as_secs_f64()).max(0.0)
        })
    }

    /// The time of the finger that a picture shows, on its own clock, in seconds.
    fn moment(&self, picture: Duration) -> f64 {
        picture.as_secs_f64() - self.late - BEHIND.as_secs_f64()
    }

    fn place_at(&self, at: f64) -> Option<Point> {
        let next = self
            .samples
            .partition_point(|(sampled, _)| sampled.as_secs_f64() <= at);
        let Some(&(end, to)) = self.samples.get(next) else {
            return self.samples.back().map(|&(_, last)| last);
        };
        let Some(&(start, from)) = next.checked_sub(1).and_then(|last| self.samples.get(last))
        else {
            return Some(to);
        };
        let part = (at - start.as_secs_f64()) / end.saturating_sub(start).as_secs_f64();
        Some(Point {
            x: from.x + (to.x - from.x) * part,
            y: from.y + (to.y - from.y) * part,
        })
    }

    /// Its speed as it leaves the screen, a second.
    pub fn release(&self, at: Duration) -> Point {
        if self.has_stopped(at) {
            return Point::default();
        }
        Point {
            x: self.speed(|place| place.x),
            y: self.speed(|place| place.y),
        }
    }

    fn has_stopped(&self, at: Duration) -> bool {
        self.samples
            .back()
            .is_none_or(|&(last, _)| at.saturating_sub(last) > STOPPED)
    }

    /// The slope, at its end, of the parabola that goes best through the samples.
    fn speed(&self, side: impl Fn(Point) -> f64) -> f64 {
        let Some(&(last, _)) = self.samples.back() else {
            return 0.0;
        };
        // The sums of the powers of the times, alone and by the places.
        let mut times = [0.0; 5];
        let mut places = [0.0; 3];
        for &(at, place) in &self.samples {
            let ago = last.saturating_sub(at);
            if ago > HORIZON {
                continue;
            }
            let time = -ago.as_secs_f64();
            for (power, sum) in (0..).zip(&mut times) {
                *sum += time.powi(power);
            }
            for (power, sum) in (0..).zip(&mut places) {
                *sum += side(place) * time.powi(power);
            }
        }
        let [count, t1, t2, t3, t4] = times;
        let [p0, p1, p2] = places;
        let around = t2 - t1 * t1 / count;
        if around <= 0.0 {
            return 0.0;
        }
        let along = p1 - t1 * p0 / count;
        let bend = t3 - t1 * t2 / count;
        let along_square = p2 - t2 * p0 / count;
        let around_square = t4 - t2 * t2 / count;
        let determinant = around * around_square - bend * bend;
        // Two samples, or several at two times, only make a line.
        if count < 3.0 || determinant <= around * around_square * 1e-9 {
            return along / around;
        }
        (along * around_square - bend * along_square) / determinant
    }
}

fn lateness(at: Duration, told: Duration) -> f64 {
    told.as_secs_f64() - at.as_secs_f64()
}

/// What goes on alone, on one line, once the finger has left it.
#[derive(Clone, Copy, Debug)]
pub struct Fling {
    distance: f64,
    lasts: Duration,
}

impl Fling {
    /// None for a finger too slow to throw anything.
    pub fn new(speed: f64) -> Option<Self> {
        if !speed.is_finite() || speed.abs() < LEAST_SPEED {
            return None;
        }
        let rate = 0.78_f64.ln() / 0.9_f64.ln();
        let weight = (INFLEXION * speed.abs().min(TOP_SPEED) / REACH).ln();
        Some(Self {
            distance: (REACH * (rate / (rate - 1.0) * weight).exp()).copysign(speed),
            lasts: Duration::from_secs_f64((weight / (rate - 1.0)).exp()),
        })
    }

    /// Where it is so long after the start.
    pub fn place(&self, after: Duration) -> f64 {
        self.distance * curve(after.as_secs_f64() / self.lasts.as_secs_f64())
    }

    pub fn is_over(&self, after: Duration) -> bool {
        after >= self.lasts
    }
}

/// One side of the screen, where the content goes the other way than the finger, as
/// a scrolling view tells it.
#[derive(Clone, Copy, Debug)]
pub struct Side {
    pub across: bool,
}

impl Side {
    pub fn of(self, point: Point) -> f64 {
        -(if self.across { point.x } else { point.y })
    }
}

/// The way of a view on one side once the finger that moved it has left: to where it
/// left, which no picture showed yet, then alone.
#[derive(Debug)]
pub struct Throw {
    finger: Finger,
    side: Side,
    last: f64,
    /// When the finger left, on its clock, in seconds.
    left: f64,
    /// How much later than the finger the pictures show it, in seconds.
    silence: f64,
    fling: Option<Fling>,
}

impl Throw {
    /// The way goes on from the last picture, of which these are the time and the
    /// silence of the finger. None for a finger that was lost.
    pub fn new(
        finger: Finger,
        side: Side,
        speed: Point,
        shown: Duration,
        silence: f64,
    ) -> Option<Self> {
        let &(left, last) = finger.samples.back()?;
        let &(first, _) = finger.samples.front()?;
        // One that rested before it was told again does not rest twice.
        let most = (finger.moment(shown) - first.as_secs_f64()).max(0.0);
        Some(Self {
            left: left.as_secs_f64(),
            silence: silence.min(most),
            last: side.of(last),
            fling: Fling::new(side.of(speed)),
            finger,
            side,
        })
    }

    /// Where it is on the picture of that time, as the finger tells it.
    pub fn place(&self, picture: Duration) -> f64 {
        match (self.fling, self.since_left(picture)) {
            (Some(fling), Some(after)) => self.last + fling.place(after),
            _ => self
                .finger
                .place_at(self.moment(picture))
                .map_or(self.last, |place| self.side.of(place)),
        }
    }

    /// How fast it goes then, a second.
    pub fn speed(&self, picture: Duration) -> f64 {
        const NEXT: Duration = Duration::from_millis(1);
        (self.place(picture + NEXT) - self.place(picture)) / NEXT.as_secs_f64()
    }

    pub fn is_over(&self, picture: Duration) -> bool {
        self.since_left(picture)
            .is_some_and(|after| self.fling.is_none_or(|fling| fling.is_over(after)))
    }

    fn moment(&self, picture: Duration) -> f64 {
        self.finger.moment(picture) - self.silence
    }

    fn since_left(&self, picture: Duration) -> Option<Duration> {
        Duration::try_from_secs_f64(self.moment(picture) - self.left).ok()
    }
}

/// How far the end of the view is pulled, by what hits it or by a finger that has
/// left it, until it is back.
#[derive(Clone, Copy, Debug)]
pub struct Bounce {
    from: f64,
    speed: f64,
}

impl Bounce {
    pub fn new(from: f64, speed: f64) -> Self {
        Self { from, speed }
    }

    pub fn place(&self, after: Duration) -> f64 {
        let time = after.as_secs_f64();
        (self.from + (self.speed + STIFFNESS * self.from) * time) * (-STIFFNESS * time).exp()
    }

    pub fn is_over(&self, after: Duration) -> bool {
        after.as_secs_f64() > 1.0 / STIFFNESS && self.place(after).abs() < 0.5
    }
}

/// The part of the way that is done at a part of the time, both from 0 to 1.
fn curve(time: f64) -> f64 {
    if time >= 1.0 {
        return 1.0;
    }
    let first = START_TENSION * INFLEXION;
    let second = 1.0 - END_TENSION * (1.0 - INFLEXION);
    // Both sides grow with this parameter.
    let (mut low, mut high) = (0.0, 1.0);
    for _ in 0..30 {
        let middle = f64::midpoint(low, high);
        let rest = 1.0 - middle;
        let reached =
            3.0 * middle * rest * (rest * first + middle * second) + middle * middle * middle;
        if reached < time {
            low = middle;
        } else {
            high = middle;
        }
    }
    let rest = 1.0 - low;
    3.0 * low * rest * (rest * START_TENSION + low) + low * low * low
}

/// The time of the pictures of the screen, which come evenly, from that of the
/// calls that draw them, which do not.
///
/// A screen has some pictures ahead. When a call comes late, it goes on showing those,
/// and the next calls come early until it has them again: each call is for one picture
/// after the last, however far apart they come.
#[derive(Clone, Debug)]
pub struct Beat {
    /// Of the last picture, in seconds.
    shown: f64,
    /// Of the last call, in seconds.
    called: Option<f64>,
    /// Between two pictures, as the screen tells it, in seconds.
    told: f64,
    /// Between two pictures, in seconds.
    pace: f64,
    /// Between the last calls, in seconds.
    gaps: Vec<f64>,
    /// How many of the first calls are still to come.
    first: usize,
    /// The calls have told the pace.
    is_sure: bool,
}

impl Beat {
    /// The first calls come at once, one for each picture that the screen has ahead.
    const FIRST: usize = 8;
    /// How many of the next ones tell the pace.
    const GAPS: usize = 24;
    /// How far from what the screen tells the calls must be for it to be wrong: screens
    /// have no closer rates.
    const OTHER: f64 = 1.17;
    /// The part of its delay on the calls that each picture makes up for: too little to
    /// be seen.
    const CATCH_UP: f64 = 0.03;
    /// How far a picture may be from its call, in pictures. Farther, the screen had none
    /// left to show.
    const APART: f64 = 6.0;

    /// How many pictures the screen shows a second: as it tells it, and as the calls of
    /// another one did.
    pub fn new(told: f64, found: Option<f64>) -> Self {
        let told = if told.is_finite() && told >= 1.0 {
            told.recip()
        } else {
            1.0 / 60.0
        };
        Self {
            shown: 0.0,
            called: None,
            told,
            pace: found.map_or(told, f64::recip),
            gaps: Vec::with_capacity(Self::GAPS),
            first: Self::FIRST,
            is_sure: false,
        }
    }

    /// The time to draw at a call, for what goes alone. All are from the same start.
    pub fn next(&mut self, now: Duration) -> Duration {
        self.draw(now.as_secs_f64(), Self::APART)
    }

    /// The same for what follows a finger, whose next moves are not known: never after
    /// the call.
    pub fn follow(&mut self, now: Duration) -> Duration {
        self.draw(now.as_secs_f64(), 0.0)
    }

    fn draw(&mut self, now: f64, before: f64) -> Duration {
        if let Some(called) = self.called {
            self.hear(now - called);
            let next = self.shown + self.pace;
            let late = now - next;
            let next = if late > Self::APART * self.pace {
                now
            } else {
                (next + Self::CATCH_UP * late).min(now + before * self.pace)
            };
            self.shown = self.shown.max(next);
        } else {
            self.shown = now;
        }
        self.called = Some(now);
        Duration::from_secs_f64(self.shown)
    }

    /// How many pictures the screen shows a second, once enough calls told it.
    pub fn rate(&self) -> Option<f64> {
        self.is_sure.then(|| self.pace.recip())
    }

    /// Finds the pace from the calls.
    fn hear(&mut self, gap: f64) {
        if self.first > 0 {
            self.first -= 1;
            return;
        }
        self.gaps.push(gap);
        if self.gaps.len() < Self::GAPS {
            return;
        }
        self.gaps.sort_by(f64::total_cmp);
        let middle = Self::GAPS / 2;
        let usual = f64::midpoint(self.gaps[middle - 1], self.gaps[middle]);
        let mean = self.gaps.iter().sum::<f64>() / Self::GAPS as f64;
        self.gaps.clear();
        // Late calls move one of them, and those that make up for them the other.
        self.pace = if usual.min(mean) > self.told * Self::OTHER {
            usual.min(mean)
        } else if usual.max(mean) < self.told / Self::OTHER {
            usual.max(mean)
        } else {
            self.told
        };
        self.is_sure = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(ms: f64) -> Duration {
        Duration::from_secs_f64(ms / 1000.0)
    }

    fn thrown(speed: f64) -> Fling {
        let Some(fling) = Fling::new(speed) else {
            panic!("{speed} throws nothing");
        };
        fling
    }

    fn down(y: f64) -> Point {
        Point { x: 0.0, y }
    }

    fn press(finger: &mut Finger, time: f64, y: f64) {
        finger.press(at(time), at(time), down(y));
    }

    fn go(finger: &mut Finger, time: f64, y: f64) {
        finger.go(at(time), at(time), down(y));
    }

    /// A finger that ends at a speed after an even start, told 120 times a second.
    fn throw(speed: f64, lasts: f64) -> (Finger, f64) {
        let mut finger = Finger::new();
        press(&mut finger, 0.0, 0.0);
        let mut time = 0.0;
        while time + 8.333 <= lasts {
            time += 8.333;
            go(
                &mut finger,
                time,
                speed / 1000.0 * time * time / (2.0 * lasts),
            );
        }
        (finger, time)
    }

    #[test]
    fn the_speed_is_that_at_the_end() {
        for speed in [600.0, -1500.0, 5000.0] {
            let (finger, end) = throw(speed, 120.0);
            let told = finger.release(at(end + 4.0)).y;
            assert!((told / (speed * end / 120.0) - 1.0).abs() < 0.01, "{told}");
        }
    }

    #[test]
    fn a_finger_that_waits_throws_nothing() {
        let (finger, end) = throw(3000.0, 120.0);
        assert_eq!(finger.release(at(end + 60.0)), Point::default());
    }

    #[test]
    fn what_was_before_a_stop_is_forgotten() {
        let (mut finger, end) = throw(3000.0, 120.0);
        go(&mut finger, end + 60.0, 200.0);
        go(&mut finger, end + 70.0, 201.0);
        let told = finger.release(at(end + 71.0)).y;
        assert!((told - 100.0).abs() < 1.0, "{told}");
    }

    #[test]
    fn a_lost_finger_throws_nothing_until_the_next_one() {
        let (mut finger, end) = throw(3000.0, 120.0);
        finger.lose();
        go(&mut finger, end + 8.0, 900.0);
        go(&mut finger, end + 16.0, 950.0);
        assert_eq!(finger.release(at(end + 17.0)), Point::default());
        assert!(finger.is_lost());
        press(&mut finger, 500.0, 0.0);
        assert!(!finger.is_lost());
        go(&mut finger, 510.0, 10.0);
        assert!(finger.release(at(511.0)).y > 900.0);
    }

    /// The screen of a phone tells a finger as often as it likes, late, and the
    /// calls that draw are late too.
    #[test]
    fn a_slow_finger_moves_a_view_evenly() {
        const PICTURE: f64 = 8.333;
        let late = [0.4, 1.9, 0.9, 1.4, 0.2];
        // By the second, so 1.67 a picture.
        let speed = 200.0;
        for sample in [2.1, 4.167, 7.3, 8.333] {
            let mut finger = Finger::new();
            finger.press(at(0.0), at(1.0), down(0.0));
            let mut beat = Beat::new(120.0, None);
            let mut told = 1_u32;
            let mut places = Vec::new();
            for picture in 1..100_u32 {
                let call = f64::from(picture) * PICTURE + late[picture as usize % 5];
                loop {
                    let time = f64::from(told) * sample;
                    let heard = time + 1.0 + late[(told as usize + 2) % 5];
                    if heard > call {
                        break;
                    }
                    finger.go(at(time), at(heard), down(speed * time / 1000.0));
                    told += 1;
                }
                let Some(place) = finger.place(beat.follow(at(call))) else {
                    panic!("the finger is on the screen");
                };
                places.push(place.y);
            }
            let step = speed * PICTURE / 1000.0;
            assert!(
                places[30..]
                    .windows(2)
                    .all(|two| (two[1] - two[0] - step).abs() < 0.25 * step),
                "{sample}: {places:?}"
            );
        }
    }

    /// The view goes from the finger to its own way without a step that is shorter or
    /// longer than those around it, whenever the finger leaves between two pictures.
    #[test]
    fn what_is_thrown_leaves_the_finger_evenly() {
        for picture in [8.333, 11.111, 16.667] {
            for (speed, leaves) in [(200.0, 90.0), (400.0, 93.0), (900.0, 97.0), (3000.0, 61.0)] {
                let mut finger = Finger::new();
                press(&mut finger, 0.0, 0.0);
                let mut time = 0.0;
                while time + 4.167 < leaves {
                    time += 4.167;
                    go(&mut finger, time, -speed * time / 1000.0);
                }
                let side = Side { across: false };
                let left = finger.release(at(leaves));
                let mut shown = 0.0;
                let mut places = Vec::new();
                while shown + picture < leaves {
                    shown += picture;
                    places.extend(finger.place(at(shown)).map(|place| side.of(place)));
                }
                let Some(way) = Throw::new(finger, side, left, at(shown), 0.0) else {
                    panic!("the finger was not lost");
                };
                while !way.is_over(at(shown)) {
                    shown += picture;
                    places.push(way.place(at(shown)));
                }
                // Before, the first ones show the finger before it moved.
                let steps: Vec<f64> = places[3..].windows(2).map(|two| two[1] - two[0]).collect();
                let even = speed * picture / 1000.0;
                assert!(
                    steps
                        .windows(2)
                        .all(|two| two[1] < two[0] + 0.01 * even && two[0] - two[1] < 0.2 * even),
                    "{picture} {speed}: {steps:?}"
                );
            }
        }
    }

    #[test]
    fn what_is_thrown_does_not_catch_up_with_a_finger_told_late() {
        let mut finger = Finger::new();
        press(&mut finger, 0.0, 0.0);
        for sample in 1..=20_u32 {
            let time = f64::from(sample) * 4.0;
            // By the millisecond.
            finger.go(at(time), at(time + 15.0), down(-time));
        }
        // The last picture, before the four last samples were told.
        let mut known = finger.clone();
        known.samples.truncate(16);
        let shown = at(89.0);
        assert_eq!(known.place(shown), Some(down(-64.0)));
        assert!((known.silence(shown) - 0.015).abs() < 1e-9);
        let side = Side { across: false };
        let left = finger.release(at(81.0));
        let Some(way) = Throw::new(finger, side, left, shown, known.silence(shown)) else {
            panic!("the finger was not lost");
        };
        assert!((way.place(shown) - 64.0).abs() < 1e-6);
        assert!((way.place(at(99.0)) - 74.0).abs() < 1e-6);
        assert!((way.place(at(109.0)) - 84.0).abs() < 0.1);
    }

    #[test]
    fn a_finger_that_rested_before_it_left_does_not_hold_the_view() {
        let mut finger = Finger::new();
        press(&mut finger, 0.0, 0.0);
        go(&mut finger, 20.0, -20.0);
        let shown = at(3000.0);
        let silence = finger.silence(shown);
        assert!(silence > 2.9);
        go(&mut finger, 3004.0, -20.5);
        let side = Side { across: false };
        let left = finger.release(at(3005.0));
        let Some(way) = Throw::new(finger, side, left, shown, silence) else {
            panic!("the finger was not lost");
        };
        assert_eq!(way.place(at(3014.1)), 20.5);
        assert!(way.is_over(at(3014.1)));
    }

    #[test]
    fn a_view_ends_where_a_slow_finger_left_it() {
        let mut finger = Finger::new();
        press(&mut finger, 0.0, 0.0);
        go(&mut finger, 20.0, 0.5);
        let side = Side { across: false };
        let left = finger.release(at(21.0));
        let Some(way) = Throw::new(finger, side, left, at(21.0), 0.0) else {
            panic!("the finger was not lost");
        };
        assert!(!way.is_over(at(21.0)) && way.is_over(at(31.0)));
        assert_eq!(way.place(at(31.0)), -0.5);
        let mut lost = Finger::new();
        lost.lose();
        assert!(Throw::new(lost, side, Point::default(), at(21.0), 0.0).is_none());
    }

    #[test]
    fn a_finger_that_is_not_told_any_more_stays_where_it_was() {
        let (mut finger, end) = throw(600.0, 120.0);
        let last = finger.place(at(end + 50.0));
        assert_eq!(last, finger.place(at(end + 500.0)));
        assert!(last.is_some());
        finger.lose();
        assert_eq!(finger.place(at(end + 501.0)), None);
    }

    #[test]
    fn samples_of_one_time_have_no_speed() {
        let mut finger = Finger::new();
        assert_eq!(finger.release(at(0.0)), Point::default());
        press(&mut finger, 5.0, 0.0);
        go(&mut finger, 5.0, 10.0);
        assert_eq!(finger.release(at(5.0)), Point::default());
    }

    /// What `OverScroller` of Android 14 answers on a screen of 160 dpi.
    #[test]
    fn it_goes_as_far_and_as_long_as_on_android() {
        for (speed, distance, lasts) in [
            (600.0, 80.0, 381.0),
            (1500.0, 393.0, 748.0),
            (3000.0, 1309.0, 1247.0),
            (5000.0, 3178.0, 1816.0),
        ] {
            let fling = thrown(-speed);
            assert!((fling.place(at(9999.0)) + distance).abs() < 1.0);
            assert!((fling.lasts.as_secs_f64() * 1000.0 - lasts).abs() < 1.0);
            assert!(fling.is_over(at(lasts + 1.0)) && !fling.is_over(at(lasts - 1.0)));
        }
    }

    #[test]
    fn it_leaves_at_the_speed_of_the_finger_and_only_brakes() {
        let fling = thrown(3000.0);
        let first = fling.place(at(8.0)) / 0.008;
        assert!((first / 3000.0 - 1.0).abs() < 0.05, "{first}");
        let steps: Vec<f64> = (0..150)
            .map(|step| {
                let from = f64::from(step) * 8.333;
                fling.place(at(from + 8.333)) - fling.place(at(from))
            })
            .collect();
        assert!(steps.windows(2).all(|two| two[1] <= two[0] + 1e-6));
        // And it lands softly.
        assert!(steps[148] < 0.5);
    }

    #[test]
    fn what_hits_the_end_comes_back() {
        let (finger, end) = throw(3000.0, 120.0);
        let speed = finger.release(at(end));
        let Some(way) = Throw::new(finger, Side { across: false }, speed, at(end), 0.0) else {
            panic!("the finger was not lost");
        };
        let bounce = Bounce::new(0.0, way.speed(at(end + 110.0)));
        assert!((-2800.0..-2300.0).contains(&bounce.speed), "{bounce:?}");
        assert_eq!(bounce.place(at(0.0)), 0.0);
        assert!(!bounce.is_over(at(0.0)) && !bounce.is_over(at(100.0)));
        assert!(bounce.place(at(41.0)) < -30.0);
        assert!(bounce.is_over(at(400.0)));
    }

    #[test]
    fn what_a_finger_pulled_comes_back_without_going_past() {
        let bounce = Bounce::new(-90.0, 0.0);
        assert_eq!(bounce.place(at(0.0)), -90.0);
        let places: Vec<f64> = (0..60)
            .map(|step| bounce.place(at(f64::from(step) * 8.333)))
            .collect();
        assert!(places.windows(2).all(|two| two[0] < two[1] && two[1] < 0.0));
        assert!(!bounce.is_over(at(100.0)) && bounce.is_over(at(400.0)));
    }

    #[test]
    fn a_slow_finger_throws_nothing_and_none_goes_past_the_top_speed() {
        assert!(Fling::new(49.0).is_none());
        assert!(Fling::new(f64::NAN).is_none());
        let top = thrown(8000.0);
        let more = thrown(20_000.0);
        assert_eq!(top.place(at(100.0)), more.place(at(100.0)));
    }

    #[test]
    fn uneven_calls_make_even_pictures() {
        let mut beat = Beat::new(120.0, None);
        let late = [0.0, 2.0, 1.0, 3.0, 0.5, 2.5];
        let mut shown = Vec::new();
        for picture in 1..200_u32 {
            let call = f64::from(picture) * 8.333 + late[picture as usize % late.len()];
            shown.push(beat.next(at(call)).as_secs_f64() * 1000.0);
        }
        let steps: Vec<f64> = shown.windows(2).map(|two| two[1] - two[0]).collect();
        assert!(
            steps.iter().all(|step| (step - 8.333).abs() < 0.2),
            "{steps:?}"
        );
    }

    /// The screen has pictures ahead, which hide the late calls: the early ones that
    /// follow must not show them.
    #[test]
    fn late_calls_that_the_screen_hides_do_not_show() {
        const AHEAD: usize = 6;
        for rate in [60.0, 90.0, 120.0] {
            let pace = 1000.0 / rate;
            let mut beat = Beat::new(rate, None);
            let mut calls: Vec<f64> = Vec::new();
            let mut shown = Vec::new();
            for picture in 0..200_usize {
                let work = if picture % 20 == 19 { 4.0 * pace } else { 2.0 };
                let ready = calls.last().map_or(0.0, |last| last + work);
                // Until the screen has shown one of those that it has.
                let room = picture.saturating_sub(AHEAD) as f64 * pace;
                calls.push(ready.max(room));
                shown.push(beat.next(at(calls[picture])).as_secs_f64() * 1000.0);
            }
            let is_uneven = |two: &[f64]| (two[1] - two[0] - pace).abs() > 0.2 * pace;
            assert!(calls.windows(2).filter(|two| is_uneven(two)).count() > 30);
            assert!(!shown.windows(2).any(is_uneven), "{rate}: {shown:?}");
        }
    }

    /// Where the finger will be is not known.
    #[test]
    fn a_picture_that_follows_a_finger_is_not_ahead_of_it() {
        let mut beat = Beat::new(120.0, None);
        let mut now = 0.0;
        for _ in 0..50 {
            now += 2.0;
            assert!(beat.follow(at(now)) <= at(now));
        }
    }

    #[test]
    fn it_does_not_believe_a_screen_that_tells_another_rate() {
        for (told, pace) in [
            (60.0, 8.333),
            (60.0, 11.111),
            (120.0, 16.667),
            (90.0, 8.333),
        ] {
            let mut beat = Beat::new(told, None);
            let mut now = 0.0;
            for _ in 0..40 {
                now += pace;
                beat.next(at(now));
            }
            let rate = beat.rate().unwrap_or_default();
            assert!((rate * pace / 1000.0 - 1.0).abs() < 0.01, "{told}: {rate}");
            // The next one knows it from the start.
            let mut beat = Beat::new(told, Some(rate));
            let mut shown = beat.next(at(0.0));
            for picture in 1..100_u32 {
                let next = beat.next(at(f64::from(picture) * pace));
                let step = (next - shown).as_secs_f64() * 1000.0;
                assert!((step / pace - 1.0).abs() < 0.01, "{told} {pace}: {step}");
                shown = next;
            }
        }
    }

    #[test]
    fn a_missed_picture_among_uneven_calls_does_not_change_the_pace() {
        let mut beat = Beat::new(120.0, None);
        let mut now = 0.0;
        for call in 0..200 {
            now += if call % 2 == 0 { 7.333 } else { 9.333 };
            if call % 20 == 19 {
                now += 8.333;
            }
            beat.next(at(now));
            let rate = beat.rate().unwrap_or(120.0);
            assert!((rate - 120.0).abs() < 1e-6, "{call}: {rate}");
        }
    }

    #[test]
    fn it_goes_on_evenly_after_missed_pictures() {
        for gap in [25.0, 50.0, 300.0] {
            let mut beat = Beat::new(120.0, None);
            let mut now = 0.0;
            let mut shown = Duration::ZERO;
            for _ in 0..20 {
                now += 8.333;
                shown = beat.next(at(now));
            }
            now += gap;
            let next = beat.next(at(now));
            // The screen had none left for so long.
            if gap > 100.0 {
                assert_eq!(next, at(now));
                shown = next;
            }
            for _ in 0..200 {
                now += 8.333;
                let next = beat.next(at(now));
                let step = (next - shown).as_secs_f64() * 1000.0;
                assert!(step > 8.3 && step < 20.0, "{gap}: {step}");
                shown = next;
            }
            assert!(shown.abs_diff(at(now)) < at(1.0), "{gap}: {shown:?}");
        }
    }

    #[test]
    fn it_follows_a_screen_that_changes_its_rate() {
        let mut beat = Beat::new(120.0, None);
        let mut now = 0.0;
        let mut shown = Duration::ZERO;
        let mut step = 0.0;
        for (pictures, pace) in [(20, 8.333), (60, 16.667), (60, 8.333)] {
            for _ in 0..pictures {
                now += pace;
                let next = beat.next(at(now));
                step = (next - shown).as_secs_f64() * 1000.0;
                shown = next;
            }
            assert!((step / pace - 1.0).abs() < 0.15, "{pace}: {step}");
            assert!(shown.abs_diff(at(now)) < at(6.0 * pace));
        }
    }
}
