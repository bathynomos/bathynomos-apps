//! The screen of the song that plays: its cover, its words, and the queue. It
//! decides what each button does, and leaves the rest to the threads and the view.

use std::sync::Arc;
use std::time::{Duration, Instant};

use bathynomos_audio_core::book::{Book, Bookmark, File, SPEEDS};
use bathynomos_audio_core::lyrics::Lyrics;
use bathynomos_audio_core::timer::{self, Step, Until};
use bathynomos_controller::buttons::{Button, Repeat as Held};
use bathynomos_design::navigation::Direction;
use jiff::Timestamp;

use crate::browsing::Rank;
use crate::listening::Listening;
use crate::playback::{Order, Playback, Ticket};
use crate::player::Report;
use crate::queue::{Queue, Repeat};
use crate::session::Command;
use crate::track::Track;

/// How far a press goes in the song, in seconds, and one of a button that is held
/// for long.
const STEP: f64 = 5.0;
const LONG_STEP: f64 = 15.0;
/// The listener who looks for a place never ends the song, in seconds.
const END: f64 = 1.0;
/// How far back and forward the buttons of a headset go in a book, in seconds.
const BACK: f64 = 15.0;
const FORWARD: f64 = 30.0;
/// An application that ends all at once forgets no more of a book than this.
const KEPT_EVERY: Duration = Duration::from_secs(10);
/// Past this much of a chapter, in seconds, going back starts it again.
const STARTED: f64 = 3.0;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Face {
    #[default]
    Cover,
    Words,
    Queue,
    /// Those of a book.
    Chapters,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Control {
    Shuffle,
    /// The song before, or the chapter.
    Previous,
    Play,
    Next,
    Repeat,
}

const CONTROLS: [Control; 5] = [
    Control::Shuffle,
    Control::Previous,
    Control::Play,
    Control::Next,
    Control::Repeat,
];

const BOOK_CONTROLS: [Control; 3] = [Control::Previous, Control::Play, Control::Next];

/// Where a button beside the cover leads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Way {
    To(Face),
    Choose(Choice),
}

/// What the listener chooses among a few values for a book.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Choice {
    Speed,
    /// When it stops by itself: one of [`timer::CHOICES`], or never.
    Timer,
}

impl Choice {
    pub fn count(self) -> usize {
        match self {
            Self::Speed => SPEEDS.len(),
            Self::Timer => timer::CHOICES.len() + 1,
        }
    }
}

const BOOK_WAYS: [Way; 3] = [
    Way::To(Face::Chapters),
    Way::Choose(Choice::Speed),
    Way::Choose(Choice::Timer),
];

/// What has the focus beside the cover, from the top to the bottom.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Focus {
    /// Puts the song in the listener's list, or takes it out.
    List,
    /// The place in the song.
    Bar,
    Control(Control),
    Way(Way),
}

/// What a finger can touch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    List,
    Control(Control),
    Way(Way),
    /// One of the values of the choice that is open.
    Value(usize),
    Chapter(usize),
    /// A line of the words.
    Line(usize),
    /// A song of the queue.
    Upcoming(usize),
    /// What takes it out.
    Removal(usize),
}

/// What the threads have to do.
#[derive(Debug, Clone, PartialEq)]
pub enum Errand {
    Play(Order<Track>),
    FindWords(Track),
    /// Remembers where the listener is in this book.
    Keep(String, Bookmark),
}

/// What the view shows once.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sign {
    /// There is nothing in this direction; `None` for a button that does nothing.
    Nudge(Option<Direction>),
    /// The listener leaves the screen.
    Leave,
    /// The song goes in their list, or out of it.
    List,
}

pub struct Playing {
    playback: Playback<Track>,
    /// The book that the songs are, if they are one.
    listening: Option<Listening>,
    face: Face,
    /// What is being chosen, and the place of the value that has the focus.
    choice: Option<(Choice, usize)>,
    /// The chapter that has the focus.
    chapter: usize,
    focus: Focus,
    /// Those of the current song, once they are found.
    words: Option<Lyrics>,
    /// They are still looked for.
    awaits_words: bool,
    /// The cover leads to them. While they are looked for, as it did for the song
    /// before: the buttons do not move at each song.
    leads_to_words: bool,
    /// The line that the listener looks at, in place of the one that is sung.
    line: Option<usize>,
    /// The upcoming song that has the focus.
    upcoming: usize,
    /// The focus is on the button that takes it out of the queue.
    is_on_removal: bool,
    /// The place that the listener looks for in the song, in seconds.
    sought: Option<f64>,
    loudness: f64,
    /// When the place in the book was last remembered.
    kept_at: Option<Instant>,
    errands: Vec<Errand>,
    signs: Vec<Sign>,
}

impl Default for Playing {
    fn default() -> Self {
        Self {
            playback: Playback::default(),
            listening: None,
            face: Face::Cover,
            choice: None,
            chapter: 0,
            focus: Focus::Control(Control::Play),
            words: None,
            awaits_words: false,
            leads_to_words: false,
            line: None,
            upcoming: 0,
            is_on_removal: false,
            sought: None,
            loudness: 1.0,
            kept_at: None,
            errands: Vec::new(),
            signs: Vec::new(),
        }
    }
}

impl Playing {
    pub fn song(&self) -> Option<&Track> {
        self.queue().current()
    }

    pub fn queue(&self) -> &Queue<Track> {
        self.playback.queue()
    }

    pub fn is_playing(&self) -> bool {
        self.playback.is_playing()
    }

    /// Whether this ticket is that of the song that plays.
    pub fn is_at(&self, ticket: Ticket) -> bool {
        self.playback.is_at(ticket)
    }

    /// Whether there is nothing left to play.
    pub fn has_ended(&self) -> bool {
        self.playback.has_ended()
    }

    /// Where the song or the chapter is, or the place that the listener looks for in it,
    /// in seconds.
    pub fn position(&self) -> f64 {
        let position = self.sought.unwrap_or(self.playback.position());
        (position - self.span().0).max(0.0)
    }

    /// Where the song is, whatever place the listener looks for, in seconds.
    pub fn reached(&self) -> f64 {
        self.playback.position()
    }

    /// That of the song or of the chapter, in seconds; zero when it is not known.
    pub fn length(&self) -> f64 {
        self.span().1
    }

    /// Where what the bar shows starts in its file, and how long it is, in seconds: the
    /// song, or the chapter of a book.
    fn span(&self) -> (f64, f64) {
        if let Some(chapter) = self.listening.as_ref().and_then(Listening::current) {
            return (chapter.start.as_secs_f64(), chapter.length.as_secs_f64());
        }
        let song = self.song().map(Track::song);
        (0.0, song.map_or(0.0, |song| song.length.as_secs_f64()))
    }

    pub fn listening(&self) -> Option<&Listening> {
        self.listening.as_ref()
    }

    /// What is being chosen, and the place of the value that has the focus.
    pub fn choice(&self) -> Option<(Choice, usize)> {
        self.choice
    }

    /// The place of the value that there is now.
    pub fn chosen(&self, choice: Choice) -> Option<usize> {
        let listening = self.listening.as_ref()?;
        match choice {
            Choice::Speed => SPEEDS.iter().position(|&it| it == listening.speed()),
            Choice::Timer => match listening.timer() {
                Some(timer) => timer::CHOICES.iter().position(|&it| it == timer.until()),
                None => Some(timer::CHOICES.len()),
            },
        }
    }

    /// The chapter that has the focus.
    pub fn chapter_focus(&self) -> usize {
        self.chapter
    }

    pub fn controls(&self) -> &'static [Control] {
        if self.listening.is_some() {
            &BOOK_CONTROLS
        } else {
            &CONTROLS
        }
    }

    pub fn face(&self) -> Face {
        self.face
    }

    pub fn focus(&self) -> Focus {
        self.focus
    }

    pub fn words(&self) -> Option<&Lyrics> {
        self.words.as_ref()
    }

    /// Whether they are still looked for.
    pub fn awaits_words(&self) -> bool {
        self.awaits_words
    }

    /// The line to show in the middle of the words.
    pub fn line(&self) -> Option<usize> {
        self.line.or_else(|| self.sung())
    }

    /// The line that is sung.
    pub fn sung(&self) -> Option<usize> {
        let time = Duration::try_from_secs_f64(self.playback.position()).ok()?;
        self.words.as_ref()?.sung_at(time)
    }

    /// Whether the listener looks at a line that A would sing.
    pub fn is_on_line(&self) -> bool {
        self.line.is_some() && self.words.as_ref().is_some_and(Lyrics::is_timed)
    }

    /// The upcoming song that has the focus, and whether it is on the button that
    /// takes it out.
    pub fn queue_focus(&self) -> (usize, bool) {
        (self.upcoming, self.is_on_removal)
    }

    /// Where the buttons beside the cover lead.
    pub fn ways(&self) -> &'static [Way] {
        if let Some(listening) = &self.listening {
            let has_chapters = listening.book().chapters().len() > 1;
            &BOOK_WAYS[usize::from(!has_chapters)..]
        } else if self.leads_to_words {
            &[Way::To(Face::Words), Way::To(Face::Queue)]
        } else {
            &[Way::To(Face::Queue)]
        }
    }

    pub fn take_errands(&mut self) -> Vec<Errand> {
        std::mem::take(&mut self.errands)
    }

    pub fn take_signs(&mut self) -> Vec<Sign> {
        std::mem::take(&mut self.signs)
    }

    /// Plays these songs, from the cover.
    pub fn play(&mut self, queue: Queue<Track>) {
        self.close_book();
        self.show_cover();
        self.change(|playback| playback.play(queue));
    }

    /// Reads a book to the listener, whose files are these.
    pub fn listen(&mut self, listening: Listening, files: Vec<Track>) {
        self.close_book();
        self.show_cover();
        let (file, at) = listening.heard();
        let speed = listening.speed();
        self.listening = Some(listening);
        self.order(Order::Speed(speed));
        self.change(|playback| playback.play_from(Queue::new(files, file), at.as_secs_f64()));
    }

    /// The book that is read goes on from where the listener was then.
    pub fn resume_book(&mut self, since: Option<Timestamp>) {
        if let Some(listening) = &mut self.listening {
            listening.resume(since);
        }
    }

    /// The listener is known to have been in the book that is read then.
    pub fn follow_book(&mut self, since: Option<Timestamp>) {
        if let Some(listening) = &mut self.listening {
            listening.follow(since);
        }
    }

    /// The chapters of this book were read in its files.
    pub fn learn_book(&mut self, id: &str, book: Arc<Book>) {
        let listening = self.listening.as_mut();
        // The queue still has the files that it had before.
        let listening = listening.filter(|it| it.id() == id && it.book().is_same(&book));
        if let Some(listening) = listening {
            // The focus stays on the chapter that is heard.
            let is_on_current = self.chapter == listening.chapter();
            listening.learn(book);
            if is_on_current {
                self.chapter = listening.chapter();
            }
        }
    }

    /// Goes on with the book from there.
    pub fn read_from(&mut self, file: usize, at: Duration) {
        self.go_to(file, at);
        if !self.is_playing() {
            self.toggle();
        }
        self.show_cover();
    }

    /// Stops this book if it is the one that is read, and forgets where it was.
    pub fn give_up(&mut self, id: &str) {
        if self.listening.as_ref().is_some_and(|it| it.id() == id) {
            self.leave_book();
            self.change(|playback| playback.play(Queue::default()));
        }
    }

    /// What plays from now on is not a book any more.
    fn close_book(&mut self) {
        self.keep_place();
        self.leave_book();
    }

    fn leave_book(&mut self) {
        if self.listening.take().is_some() {
            self.choice = None;
            self.show_cover();
            self.order(Order::Speed(1.0));
            self.be_as_loud(1.0);
        }
    }

    /// What is to be remembered of the book that is read, after its identifier.
    pub fn bookmark(&self) -> Option<(String, Bookmark)> {
        let listening = self.listening.as_ref()?;
        let bookmark = listening.bookmark()?;
        Some((listening.id().to_owned(), bookmark))
    }

    fn keep_place(&mut self) {
        let bookmark = self.bookmark();
        let errand = bookmark.map(|(id, bookmark)| Errand::Keep(id, bookmark));
        self.errands.extend(errand);
    }

    fn show_cover(&mut self) {
        self.face = Face::Cover;
        self.focus = Focus::Control(Control::Play);
    }

    fn order(&mut self, order: Order<Track>) {
        self.errands.push(Errand::Play(order));
    }

    /// Plays these songs too, or now if nothing plays. A book is read to its end first.
    pub fn add(&mut self, rank: Rank, songs: Vec<Track>) {
        let is_book = self.listening.is_some();
        self.change(|playback| match rank {
            Rank::Next if !is_book => playback.insert_next(songs),
            _ => playback.extend(songs),
        });
    }

    /// The next song was copied from the server, or its copy is gone.
    pub fn find_next_again(&mut self) {
        self.change(Playback::find_next_again);
    }

    /// The words of a song were looked for.
    pub fn learn(&mut self, track: &Track, words: Option<Lyrics>) {
        if self.song() == Some(track) {
            let is_said = |words: &Lyrics| words.lines().iter().any(|it| !it.text.is_empty());
            self.words = words.filter(is_said);
            self.awaits_words = false;
            self.leads_to_words = self.words.is_some();
            if !self.leads_to_words && self.focus == Focus::Way(Way::To(Face::Words)) {
                self.focus = Focus::Way(Way::To(Face::Queue));
            }
        }
    }

    pub fn take(&mut self, report: Report, now: Instant) {
        let before = self.queue().upcoming().len();
        self.change(|playback| playback.take(report));
        if matches!(report, Report::Reached(ticket, _) if self.is_at(ticket)) {
            self.reach(now);
        }
        let count = self.queue().upcoming().len();
        // The focus stays on the same song, unless it is the one that starts.
        let gone = before.saturating_sub(count);
        self.is_on_removal &= gone <= self.upcoming && count > 0;
        self.upcoming = self.upcoming.saturating_sub(gone);
    }

    /// Puts the focus on what a finger touches. False when it is not there any more.
    pub fn point(&mut self, target: Target) -> bool {
        match (target, self.face) {
            (Target::Value(place), _) => match &mut self.choice {
                Some((choice, focus)) if place < choice.count() => *focus = place,
                _ => return false,
            },
            _ if self.choice.is_some() => return false,
            (Target::List, Face::Cover) if self.listening.is_none() => self.focus = Focus::List,
            (Target::Control(control), Face::Cover) if self.controls().contains(&control) => {
                self.focus = Focus::Control(control);
            }
            (Target::Way(way), Face::Cover) if self.ways().contains(&way) => {
                self.focus = Focus::Way(way);
            }
            (Target::Chapter(place), Face::Chapters) if place < self.chapters() => {
                self.chapter = place;
            }
            (Target::Line(line), Face::Words) => {
                let lines = self.words.as_ref().map_or(&[][..], Lyrics::lines);
                if !self.is_timed() || lines.get(line).is_none_or(|it| it.text.is_empty()) {
                    return false;
                }
                self.line = Some(line);
            }
            (Target::Upcoming(place) | Target::Removal(place), Face::Queue)
                if place < self.queue().upcoming().len() =>
            {
                self.upcoming = place;
                self.is_on_removal = matches!(target, Target::Removal(_));
            }
            _ => return false,
        }
        true
    }

    /// A finger is on this part of the bar, from 0 to 1. The song goes on from there
    /// once it leaves.
    pub fn slide(&mut self, part: f64) {
        let (start, length) = self.span();
        self.seek_to(start + part * length);
    }

    /// Looks for this place in the file, in seconds.
    fn seek_to(&mut self, position: f64) {
        let file = self.queue().place();
        let file = |it: &Listening| it.book().files().get(file).map(|file| file.length);
        let length = match &self.listening {
            Some(listening) => file(listening),
            None => self.song().map(|track| track.song().length),
        };
        let last = (length.unwrap_or_default().as_secs_f64() - END).max(0.0);
        if !self.playback.has_ended() && last > 0.0 {
            self.sought = Some(position.clamp(0.0, last));
        }
    }

    /// Forgets the place that was looked for.
    pub fn cancel_slide(&mut self) {
        self.sought = None;
    }

    /// Goes on from the place that was looked for.
    pub fn arrive(&mut self) {
        if let Some(position) = self.sought.take() {
            self.change(|playback| playback.seek(position));
            self.follow_listener();
        }
    }

    /// The listener went somewhere else in the book.
    fn follow_listener(&mut self) {
        let at = Duration::try_from_secs_f64(self.playback.position()).unwrap_or_default();
        let file = self.queue().place();
        if let Some(listening) = &mut self.listening {
            listening.go_to(file, at);
            self.keep_place();
        }
    }

    /// The sound of a book goes on.
    fn reach(&mut self, now: Instant) {
        let at = Duration::try_from_secs_f64(self.playback.position()).unwrap_or_default();
        let file = self.queue().place();
        let Some(listening) = &mut self.listening else {
            return;
        };
        listening.reach(file, at);
        // A seek is told even while the book stands still.
        if !self.playback.is_playing() {
            return;
        }
        let step = listening.time(now);
        if self.kept_at.is_none_or(|kept| now >= kept + KEPT_EVERY) {
            self.kept_at = Some(now);
            self.keep_place();
        }
        match step {
            None => {}
            Some(Step::GoesOn(loudness)) => self.be_as_loud(loudness),
            Some(Step::Stops) => {
                let mut until = None;
                if let Some(listening) = &mut self.listening {
                    until = listening.timer().map(timer::Timer::until);
                    listening.stop_at(None);
                }
                self.toggle();
                self.be_as_loud(1.0);
                // What faded was not heard.
                if matches!(until, Some(Until::After(_))) {
                    self.step(-timer::FADE.as_secs_f64());
                }
            }
        }
    }

    fn be_as_loud(&mut self, loudness: f64) {
        if self.loudness != loudness {
            self.loudness = loudness;
            self.order(Order::Loudness(loudness));
        }
    }

    /// Goes this far in the book, in seconds, from file to file.
    fn step(&mut self, distance: f64) {
        let Some(listening) = &self.listening else {
            return;
        };
        let (file, at) = listening.heard();
        let (to, place) = listening.book().away_from(file, at, distance);
        self.go_to(to, place);
    }

    fn go_to(&mut self, file: usize, at: Duration) {
        self.change(|playback| playback.go_to(file, at.as_secs_f64()));
        self.follow_listener();
    }

    /// Goes to the start of a chapter. False when there is none.
    fn go_to_chapter(&mut self, chapter: Option<usize>) -> bool {
        let listening = self.listening.as_ref();
        let chapter = listening
            .zip(chapter)
            .and_then(|(it, chapter)| it.book().chapters().get(chapter));
        let Some((file, start)) = chapter.map(|it| (it.file, it.start)) else {
            return false;
        };
        self.go_to(file, start);
        true
    }

    fn chapters(&self) -> usize {
        let listening = self.listening.as_ref();
        listening.map_or(0, |it| it.book().chapters().len())
    }

    /// Does what the system asks, whatever the listener sees.
    pub fn obey(&mut self, command: Command) {
        match command {
            Command::Play if !self.is_playing() => self.toggle(),
            Command::Pause if self.is_playing() => self.toggle(),
            Command::Play | Command::Pause => {}
            // The buttons of a headset, which nobody looks at, must not lose the place.
            Command::Next if self.listening.is_some() => self.step(FORWARD),
            Command::Previous if self.listening.is_some() => self.step(-BACK),
            Command::Next if self.can_skip() => self.change(Playback::skip),
            Command::Next => {}
            Command::Previous => self.change(Playback::go_back),
            Command::Seek(position) => {
                self.seek_to(position);
                self.arrive();
            }
        }
    }

    pub fn press(&mut self, button: Button) {
        match self.face {
            _ if self.song().is_none() && button != Button::Back => self.nudge(None),
            _ if self.choice.is_some() => self.press_in_choice(button),
            Face::Cover => self.press_beside_cover(button),
            Face::Words => self.press_in_words(button),
            Face::Queue => self.press_in_queue(button),
            Face::Chapters => self.press_in_chapters(button),
        }
    }

    pub fn repeat(&mut self, held: Held) {
        match (held.button, self.focus) {
            (Button::Left, Focus::Bar) if held.long => self.look_for(-LONG_STEP),
            (Button::Right, Focus::Bar) if held.long => self.look_for(LONG_STEP),
            _ => self.press(held.button),
        }
    }

    /// The song goes on from the place that was looked for once the button is up:
    /// a server is not asked for all those on the way.
    pub fn release(&mut self, button: Button) {
        if matches!(button, Button::Left | Button::Right) {
            self.arrive();
        }
    }

    fn press_beside_cover(&mut self, button: Button) {
        match button {
            Button::Up => self.move_across(Direction::Up),
            Button::Down => self.move_across(Direction::Down),
            Button::Left => self.move_along(Direction::Left),
            Button::Right => self.move_along(Direction::Right),
            Button::Confirm => match self.focus {
                Focus::List => self.signs.push(Sign::List),
                Focus::Bar => self.toggle(),
                Focus::Control(control) => self.act(control),
                Focus::Way(Way::To(face)) => self.show(face),
                Focus::Way(Way::Choose(choice)) => {
                    self.choice = Some((choice, self.chosen(choice).unwrap_or(0)));
                }
            },
            Button::Action if self.ways().contains(&Way::To(Face::Words)) => self.show(Face::Words),
            Button::Back => {
                // The page behind shows where the listener is in the book.
                self.keep_place();
                self.signs.push(Sign::Leave);
            }
            _ => self.nudge(None),
        }
    }

    fn act(&mut self, control: Control) {
        match control {
            Control::Shuffle => {
                let is_shuffled = !self.queue().is_shuffled();
                self.change(|playback| playback.shuffle(is_shuffled, &mut rand::rng()));
            }
            Control::Previous if self.listening.is_some() => self.go_back_in_book(),
            Control::Next if self.listening.is_some() => {
                let next = self.listening.as_ref().map(|it| it.chapter() + 1);
                if !self.go_to_chapter(next) {
                    self.nudge(None);
                }
            }
            Control::Previous => self.change(Playback::go_back),
            Control::Play => self.toggle(),
            Control::Next if self.can_skip() => self.change(Playback::skip),
            Control::Next => self.nudge(None),
            Control::Repeat => {
                let repeat = match self.queue().repeat {
                    Repeat::Off => Repeat::All,
                    Repeat::All => Repeat::One,
                    Repeat::One => Repeat::Off,
                };
                self.change(|playback| playback.repeat(repeat));
            }
        }
    }

    /// Goes to the next song or chapter, if there is one.
    pub fn skip(&mut self) {
        if self.can_skip() {
            self.act(Control::Next);
        }
    }

    /// Whether another song or chapter comes after this one, when the listener asks for
    /// it.
    pub fn can_skip(&self) -> bool {
        if let Some(listening) = &self.listening {
            return listening.chapter() + 1 < self.chapters();
        }
        let queue = self.queue();
        queue.upcoming().len() > 0 || (queue.repeat == Repeat::All && !queue.is_empty())
    }

    pub fn toggle(&mut self) {
        let ended = self.listening.as_ref().filter(|_| self.has_ended());
        if let Some(listening) = ended {
            // A book that was heard to its end starts over. One that failed goes on from
            // the last place that was heard.
            let (file, at) = if self.playback.is_over() && listening.book().ends_here() {
                (0, Duration::ZERO)
            } else {
                listening.heard()
            };
            self.go_to(file, at);
            if self.is_playing() {
                return;
            }
        }
        self.change(Playback::toggle);
    }

    fn go_back_in_book(&mut self) {
        let is_started = self.position() > STARTED;
        let chapter = self.listening.as_ref().map_or(0, Listening::chapter);
        self.go_to_chapter(Some(chapter.saturating_sub(usize::from(!is_started))));
    }

    fn press_in_choice(&mut self, button: Button) {
        let Some((choice, focus)) = self.choice else {
            return;
        };
        match button {
            Button::Up if focus > 0 => self.choice = Some((choice, focus - 1)),
            Button::Down if focus + 1 < choice.count() => {
                self.choice = Some((choice, focus + 1));
            }
            Button::Confirm => {
                self.choice = None;
                self.choose(choice, focus);
            }
            Button::Back => self.choice = None,
            _ => self.nudge(direction_of(button)),
        }
    }

    fn choose(&mut self, choice: Choice, value: usize) {
        let Some(listening) = &mut self.listening else {
            return;
        };
        match choice {
            Choice::Speed => {
                if let Some(&speed) = SPEEDS.get(value) {
                    listening.hasten(speed);
                    self.order(Order::Speed(speed));
                    self.keep_place();
                }
            }
            Choice::Timer => {
                listening.stop_at(timer::CHOICES.get(value).copied());
                self.be_as_loud(1.0);
            }
        }
    }

    fn press_in_chapters(&mut self, button: Button) {
        match button {
            Button::Up if self.chapter > 0 => self.chapter -= 1,
            Button::Down if self.chapter + 1 < self.chapters() => self.chapter += 1,
            Button::Confirm => {
                self.go_to_chapter(Some(self.chapter));
                if !self.is_playing() {
                    self.toggle();
                }
                self.show(Face::Cover);
            }
            Button::Back => self.show(Face::Cover),
            _ => self.nudge(direction_of(button)),
        }
    }

    /// Goes up or down beside the cover.
    fn move_across(&mut self, direction: Direction) {
        let focus = match (self.focus, direction) {
            (Focus::Control(_), Direction::Up) => Some(Focus::Bar),
            (Focus::Control(_), _) => self.ways().first().map(|&way| Focus::Way(way)),
            (Focus::Bar, Direction::Up) if self.listening.is_none() => Some(Focus::List),
            (Focus::List, Direction::Down) => Some(Focus::Bar),
            (Focus::Bar, Direction::Down) | (Focus::Way(_), Direction::Up) => {
                Some(Focus::Control(Control::Play))
            }
            _ => None,
        };
        self.focus_on(focus, direction);
    }

    /// Goes left or right beside the cover.
    fn move_along(&mut self, direction: Direction) {
        let is_right = direction == Direction::Right;
        let focus = match self.focus {
            Focus::List => None,
            Focus::Bar => {
                self.look_for(if is_right { STEP } else { -STEP });
                return;
            }
            Focus::Control(control) => {
                beside(self.controls(), &control, is_right).map(Focus::Control)
            }
            Focus::Way(way) => beside(self.ways(), &way, is_right).map(Focus::Way),
        };
        self.focus_on(focus, direction);
    }

    fn focus_on(&mut self, focus: Option<Focus>, direction: Direction) {
        match focus {
            Some(focus) => self.focus = focus,
            None => self.nudge(Some(direction)),
        }
    }

    fn look_for(&mut self, distance: f64) {
        let last = self.length() - END;
        let from = self.position();
        let to = (from + distance).clamp(0.0, last.max(0.0));
        if self.playback.has_ended() || last <= 0.0 || to == from {
            let is_right = distance > 0.0;
            self.nudge(Some(if is_right {
                Direction::Right
            } else {
                Direction::Left
            }));
        } else {
            self.sought = Some(self.span().0 + to);
        }
    }

    fn press_in_words(&mut self, button: Button) {
        match button {
            Button::Up => self.look_at_line(Direction::Up),
            Button::Down => self.look_at_line(Direction::Down),
            Button::Confirm => match self.line.filter(|_| self.is_on_line()) {
                Some(line) => self.sing(line),
                None => self.toggle(),
            },
            Button::Back if self.is_on_line() => self.line = None,
            Button::Back | Button::Action => self.show(Face::Cover),
            Button::Left => self.nudge(Some(Direction::Left)),
            Button::Right => self.nudge(Some(Direction::Right)),
            _ => self.nudge(None),
        }
    }

    /// Goes to the closest line that has words.
    fn look_at_line(&mut self, direction: Direction) {
        let lines = self.words.as_ref().map_or(&[][..], Lyrics::lines);
        let is_said = |line: &usize| !lines[*line].text.is_empty();
        let line = if direction == Direction::Down {
            let next = self.line().map_or(0, |line| line + 1);
            // Words without times show their first line.
            let next = next.max(usize::from(!self.is_timed()));
            (next..lines.len()).find(is_said)
        } else {
            (0..self.line().unwrap_or(0)).rev().find(is_said)
        };
        match line {
            Some(_) => self.line = line,
            None => self.nudge(Some(direction)),
        }
    }

    fn is_timed(&self) -> bool {
        self.words.as_ref().is_some_and(Lyrics::is_timed)
    }

    fn sing(&mut self, line: usize) {
        self.line = None;
        let lines = self.words.as_ref().map_or(&[][..], Lyrics::lines);
        if let Some(line) = lines.get(line) {
            let at = line.at.as_secs_f64();
            if !self.is_playing() {
                self.toggle();
            }
            self.change(|playback| playback.seek(at));
        }
    }

    fn press_in_queue(&mut self, button: Button) {
        let count = self.queue().upcoming().len();
        let upcoming = self.upcoming;
        match button {
            Button::Up if upcoming > 0 => self.upcoming -= 1,
            Button::Down if upcoming + 1 < count => self.upcoming += 1,
            Button::Right if count > 0 && !self.is_on_removal => self.is_on_removal = true,
            Button::Left if self.is_on_removal => self.is_on_removal = false,
            Button::Confirm if self.is_on_removal => {
                self.change(|playback| playback.remove(upcoming));
                self.upcoming = upcoming.min(count.saturating_sub(2));
                self.is_on_removal = count > 1;
            }
            Button::Confirm if count > 0 => {
                self.change(|playback| playback.jump(upcoming));
                self.upcoming = 0;
            }
            Button::Back => self.show(Face::Cover),
            _ => self.nudge(direction_of(button)),
        }
    }

    fn show(&mut self, face: Face) {
        self.face = face;
        self.line = None;
        self.upcoming = 0;
        self.is_on_removal = false;
        self.chapter = self.listening.as_ref().map_or(0, Listening::chapter);
    }

    fn nudge(&mut self, direction: Option<Direction>) {
        self.signs.push(Sign::Nudge(direction));
    }

    /// Does something with the songs, and follows them.
    fn change(&mut self, act: impl FnOnce(&mut Playback<Track>) -> Vec<Order<Track>>) {
        let before = self.song().cloned();
        let was_playing = self.is_playing();
        let orders = act(&mut self.playback);
        self.errands.extend(orders.into_iter().map(Errand::Play));
        let song = self.song().cloned();
        if was_playing
            && !self.is_playing()
            && let Some(listening) = &mut self.listening
        {
            listening.rest();
            if self.playback.is_over() {
                listening.finish();
            }
            self.keep_place();
        }
        if song == before {
            return;
        }
        let files = self.listening.as_ref().map(|it| it.book().files());
        let is_of_book = |files: &[File]| {
            let id = song.as_ref().map(|track| &track.song().id);
            files.iter().any(|file| Some(&file.id) == id)
        };
        if files.is_some_and(|files| !is_of_book(files)) {
            self.close_book();
        }
        self.sought = None;
        self.line = None;
        self.words = None;
        // Nobody sings a book.
        let sung = song.filter(|_| self.listening.is_none());
        self.awaits_words = sung.is_some();
        self.errands.extend(sung.map(Errand::FindWords));
    }
}

/// What is on the left or on the right of this.
pub(crate) fn beside<T: Copy + PartialEq>(all: &[T], it: &T, is_right: bool) -> Option<T> {
    let place = all.iter().position(|one| one == it)?;
    let place = if is_right {
        place + 1
    } else {
        place.checked_sub(1)?
    };
    all.get(place).copied()
}

pub(crate) fn direction_of(button: Button) -> Option<Direction> {
    match button {
        Button::Up => Some(Direction::Up),
        Button::Down => Some(Direction::Down),
        Button::Left => Some(Direction::Left),
        Button::Right => Some(Direction::Right),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::track;
    use bathynomos_audio_core::book::Mark;
    use bathynomos_audio_core::library::Song;

    const TIMED: &str = "[00:10]One\n[00:20]\n[00:30]Three";

    fn track(title: &str) -> Track {
        track::test::track(Song {
            id: title.to_owned(),
            title: title.to_owned(),
            length: Duration::from_secs(100),
            ..Song::default()
        })
    }

    /// Plays these songs, the first of which has started.
    fn playing(titles: &[&str]) -> Playing {
        let mut playing = Playing::default();
        let tracks = titles.iter().map(|title| track(title)).collect();
        playing.play(Queue::new(tracks, 0));
        playing.take(Report::Started(1), Instant::now());
        playing.take_errands();
        playing
    }

    fn with_words(words: &str) -> Playing {
        let mut playing = playing(&["a", "b"]);
        let song = playing.song().cloned();
        if let Some(song) = song {
            playing.learn(&song, Some(Lyrics::parse(words)));
        }
        assert!(!playing.awaits_words());
        playing.press(Button::Action);
        assert_eq!(playing.face(), Face::Words);
        playing.take(Report::Reached(1, 0.0), Instant::now());
        playing
    }

    fn press(playing: &mut Playing, buttons: &[Button]) {
        for button in buttons {
            playing.press(*button);
            playing.release(*button);
        }
    }

    fn titles(playing: &Playing) -> Vec<&str> {
        let queue = playing.queue();
        let songs = queue.current().into_iter().chain(queue.upcoming());
        songs.map(|track| &*track.song().title).collect()
    }

    fn sought(playing: &mut Playing) -> Vec<f64> {
        let errands = playing.take_errands().into_iter();
        let places = errands.filter_map(|errand| match errand {
            Errand::Play(Order::Seek(position)) => Some(position),
            _ => None,
        });
        places.collect()
    }

    #[test]
    fn a_song_that_starts_has_its_words_looked_for() {
        let mut playing = Playing::default();
        let (first, second) = (track("a"), track("b"));
        playing.play(Queue::new(vec![first.clone(), second.clone()], 0));
        let errands = playing.take_errands();
        assert_eq!(errands.last(), Some(&Errand::FindWords(first.clone())));
        playing.learn(&first, Some(Lyrics::parse(TIMED)));
        press(&mut playing, &[Button::Down]);
        assert_eq!(playing.focus(), Focus::Way(Way::To(Face::Words)));
        playing.take(Report::Started(2), Instant::now());
        assert_eq!(playing.focus(), Focus::Way(Way::To(Face::Words)));
        assert_eq!(playing.words(), None);
        // They came too late.
        playing.learn(&first, Some(Lyrics::parse(TIMED)));
        assert_eq!(playing.words(), None);
        // Nobody sings in this one.
        playing.learn(&second, Some(Lyrics::parse("[00:00]")));
        assert_eq!(playing.focus(), Focus::Way(Way::To(Face::Queue)));
        assert_eq!(playing.ways(), [Way::To(Face::Queue)]);
        let errands = playing.take_errands();
        assert_eq!(errands.last(), Some(&Errand::FindWords(second)));
    }

    #[test]
    fn without_a_song_the_listener_can_only_leave() {
        let mut playing = Playing::default();
        press(&mut playing, &[Button::Down, Button::Confirm]);
        assert_eq!(playing.face(), Face::Cover);
        assert!(!playing.take_signs().contains(&Sign::Leave));
        press(&mut playing, &[Button::Back]);
        assert_eq!(playing.take_signs(), [Sign::Leave]);
    }

    #[test]
    fn a_song_goes_to_the_place_that_was_looked_for_once_the_button_is_up() {
        let mut playing = playing(&["a", "b"]);
        playing.take(Report::Reached(1, 50.0), Instant::now());
        playing.press(Button::Up);
        assert_eq!(playing.focus(), Focus::Bar);
        playing.press(Button::Right);
        for _ in 0..2 {
            playing.repeat(Held {
                button: Button::Right,
                long: true,
            });
        }
        playing.take(Report::Reached(1, 51.0), Instant::now());
        assert_eq!(playing.position(), 50.0 + STEP + 2.0 * LONG_STEP);
        assert!(sought(&mut playing).is_empty());
        playing.release(Button::Right);
        assert_eq!(sought(&mut playing), [85.0]);
        press(&mut playing, &[Button::Right; 5]);
        assert_eq!(playing.position(), 99.0);
        assert_eq!(
            playing.take_signs().last(),
            Some(&Sign::Nudge(Some(Direction::Right)))
        );
        // The place was in the song that has just ended.
        playing.press(Button::Left);
        playing.take(Report::Started(2), Instant::now());
        playing.release(Button::Left);
        assert_eq!(playing.position(), 0.0);
    }

    #[test]
    fn the_words_follow_the_song_until_a_line_is_chosen() {
        let mut playing = with_words(TIMED);
        assert_eq!(playing.line(), None);
        assert!(playing.words().is_some());
        playing.take(Report::Reached(1, 12.0), Instant::now());
        assert_eq!((playing.line(), playing.is_on_line()), (Some(0), false));
        press(&mut playing, &[Button::Down]);
        assert_eq!((playing.line(), playing.sung()), (Some(2), Some(0)));
        press(&mut playing, &[Button::Back]);
        assert_eq!((playing.face(), playing.line()), (Face::Words, Some(0)));
        press(&mut playing, &[Button::Down, Button::Confirm]);
        assert_eq!(sought(&mut playing), [30.0]);
        assert_eq!((playing.line(), playing.is_on_line()), (Some(2), false));
        press(&mut playing, &[Button::Confirm]);
        assert!(!playing.is_playing());
        press(&mut playing, &[Button::Up, Button::Confirm]);
        assert!(playing.is_playing());
        press(&mut playing, &[Button::Back]);
        assert_eq!(playing.face(), Face::Cover);
    }

    #[test]
    fn words_without_times_are_read_line_by_line() {
        let mut playing = with_words("One\n\nThree");
        press(&mut playing, &[Button::Down]);
        assert_eq!((playing.line(), playing.is_on_line()), (Some(2), false));
        press(&mut playing, &[Button::Up, Button::Up]);
        assert_eq!(playing.line(), Some(0));
        press(&mut playing, &[Button::Confirm]);
        assert!(!playing.is_playing());
        press(&mut playing, &[Button::Back]);
        assert_eq!(playing.face(), Face::Cover);
    }

    #[test]
    fn a_song_of_the_queue_is_chosen_or_taken_out() {
        let mut playing = playing(&["a", "b", "c", "d"]);
        press(&mut playing, &[Button::Down, Button::Confirm]);
        assert_eq!(playing.face(), Face::Queue);
        press(
            &mut playing,
            &[Button::Down, Button::Right, Button::Confirm],
        );
        assert_eq!(titles(&playing), ["a", "b", "d"]);
        assert_eq!(playing.queue_focus(), (1, true));
        press(&mut playing, &[Button::Confirm]);
        assert_eq!(playing.queue_focus(), (0, true));
        press(&mut playing, &[Button::Left, Button::Confirm]);
        assert_eq!(titles(&playing), ["b"]);
        press(&mut playing, &[Button::Right, Button::Confirm]);
        assert_eq!(titles(&playing), ["b"]);
    }

    #[test]
    fn the_focus_stays_on_a_song_of_the_queue_that_moves_up() {
        let mut playing = playing(&["a", "b", "c", "d"]);
        press(&mut playing, &[Button::Down, Button::Confirm]);
        press(&mut playing, &[Button::Down, Button::Right]);
        playing.take(Report::Started(2), Instant::now());
        assert_eq!(playing.queue_focus(), (0, true));
        // The button would take out another song.
        playing.take(Report::Started(3), Instant::now());
        assert_eq!(playing.queue_focus(), (0, false));
    }

    #[test]
    fn no_button_leads_out_of_what_is_there() {
        let buttons = [
            Button::Up,
            Button::Down,
            Button::Left,
            Button::Right,
            Button::Confirm,
            Button::Back,
            Button::Action,
            Button::Menu,
        ];
        let mut playing = with_words(TIMED);
        for _ in 0..20_000 {
            press(
                &mut playing,
                &[buttons[rand::random_range(0..buttons.len())]],
            );
            let count = playing.queue().upcoming().len();
            assert!(playing.queue_focus().0 < count.max(1));
            assert!(count > 0 || !playing.queue_focus().1);
            let lines = playing.words().map_or(0, |words| words.lines().len());
            assert!(playing.line().is_none_or(|line| line < lines));
            if let Focus::Way(face) = playing.focus() {
                assert!(playing.ways().contains(&face));
            }
            assert!((0.0..100.0).contains(&playing.position()));
        }
    }

    #[test]
    fn the_song_goes_on_from_where_a_finger_leaves_the_bar() {
        let mut playing = playing(&["a", "b"]);
        playing.take(Report::Reached(1, 10.0), Instant::now());
        playing.slide(0.5);
        assert_eq!(playing.position(), 50.0);
        playing.cancel_slide();
        assert_eq!(playing.position(), 10.0);
        playing.slide(0.7);
        playing.arrive();
        assert_eq!(playing.position(), 70.0);
        // Not the very end, where there is nothing to hear.
        playing.slide(2.0);
        assert!(playing.position() < playing.length());
    }

    #[test]
    fn a_finger_only_points_at_what_the_face_has() {
        let mut playing = playing(&["a", "b", "c"]);
        assert!(!playing.point(Target::Way(Way::To(Face::Words))));
        assert!(!playing.point(Target::Upcoming(0)));
        assert!(playing.point(Target::Way(Way::To(Face::Queue))));
        playing.press(Button::Confirm);
        assert!(!playing.point(Target::Control(Control::Play)));
        assert!(!playing.point(Target::Removal(2)));
        assert!(playing.point(Target::Removal(1)));
        playing.press(Button::Confirm);
        assert!(!playing.point(Target::Removal(1)));
    }

    /// Reads a book of two files, the first of which has two chapters of fifty seconds.
    fn reading() -> Playing {
        let mark = |start| Mark {
            title: None,
            start: Duration::from_secs(start),
        };
        let files = [("a", vec![mark(0), mark(50)]), ("b", vec![])];
        let files = files.map(|(id, marks)| File {
            id: id.to_owned(),
            title: id.to_owned(),
            length: Duration::from_secs(100),
            marks,
        });
        let book = Arc::new(Book::new(files.into()));
        let listening = Listening::new("a".into(), book, 1.5, (0, Duration::from_secs(20)));
        let mut playing = Playing::default();
        playing.listen(listening, vec![track("a"), track("b")]);
        let errands = playing.take_errands();
        assert!(errands.contains(&Errand::Play(Order::Speed(1.5))));
        assert!(matches!(errands[1], Errand::Play(Order::Open(_, 1, 20.0))));
        assert!(!playing.awaits_words());
        hear(&mut playing, 1, 20.0);
        playing
    }

    fn hear(playing: &mut Playing, ticket: Ticket, position: f64) {
        playing.take(Report::Started(ticket), Instant::now());
        playing.take(Report::Reached(ticket, position), Instant::now());
    }

    fn heard(playing: &Playing) -> Option<(usize, u64)> {
        let (file, at) = playing.listening()?.heard();
        Some((file, at.as_secs()))
    }

    #[test]
    fn a_book_shows_its_chapters_and_goes_through_them() {
        let mut playing = reading();
        assert_eq!((playing.position(), playing.length()), (20.0, 50.0));
        playing.act(Control::Next);
        assert_eq!((playing.position(), playing.length()), (0.0, 50.0));
        assert_eq!(heard(&playing), Some((0, 50)));
        playing.act(Control::Previous);
        assert_eq!(heard(&playing), Some((0, 0)));
        press(&mut playing, &[Button::Down, Button::Confirm]);
        assert_eq!(
            (playing.face(), playing.chapter_focus()),
            (Face::Chapters, 0)
        );
        press(&mut playing, &[Button::Down, Button::Down, Button::Confirm]);
        assert_eq!(
            (playing.face(), heard(&playing)),
            (Face::Cover, Some((1, 0)))
        );
        assert_eq!(playing.length(), 100.0);
    }

    #[test]
    fn the_place_in_a_book_is_kept_as_the_listener_leaves_the_player() {
        let mut playing = reading();
        playing.take_errands();
        hear(&mut playing, 1, 21.0);
        assert!(playing.take_errands().is_empty());
        press(&mut playing, &[Button::Back]);
        let errands = playing.take_errands();
        let Some(Errand::Keep(_, bookmark)) = errands.first() else {
            panic!("the place is not kept");
        };
        assert_eq!(bookmark.place.at, Duration::from_secs(21));
    }

    #[test]
    fn a_book_whose_end_is_not_there_does_not_start_over() {
        let file = File {
            id: "a".to_owned(),
            title: "a".to_owned(),
            length: Duration::from_secs(100),
            marks: Vec::new(),
        };
        let length = Duration::from_secs(300);
        let book = Arc::new(Book::within(vec![(Duration::ZERO, file)], length));
        let mut playing = Playing::default();
        let listening = Listening::new("a".into(), book, 1.0, (0, Duration::ZERO));
        playing.listen(listening, vec![track("a")]);
        hear(&mut playing, 1, 99.0);
        playing.take(Report::Ended(1), Instant::now());
        assert!(playing.has_ended());
        playing.toggle();
        assert!(heard(&playing) >= Some((0, 99)));
    }

    #[test]
    fn a_step_leaves_a_file_for_the_other_and_a_pause_lasts() {
        let mut playing = reading();
        playing.toggle();
        playing.obey(Command::Next);
        playing.obey(Command::Next);
        playing.obey(Command::Next);
        assert_eq!(heard(&playing), Some((1, 10)));
        assert!(!playing.is_playing());
        playing.obey(Command::Previous);
        assert_eq!(heard(&playing), Some((0, 95)));
    }

    #[test]
    fn the_bar_goes_through_the_chapter_by_small_steps_and_faster_when_held() {
        let mut playing = reading();
        press(&mut playing, &[Button::Up, Button::Left]);
        assert_eq!(heard(&playing), Some((0, 15)));
        playing.press(Button::Right);
        playing.repeat(Held {
            button: Button::Right,
            long: true,
        });
        playing.release(Button::Right);
        assert_eq!(heard(&playing), Some((0, 35)));
    }

    #[test]
    fn a_finger_on_the_bar_stays_in_the_chapter() {
        let mut playing = reading();
        playing.act(Control::Next);
        playing.slide(0.5);
        assert_eq!(playing.position(), 25.0);
        playing.arrive();
        assert_eq!(heard(&playing), Some((0, 75)));
    }

    #[test]
    fn the_timer_stops_the_book_a_little_before_what_faded() {
        let mut playing = reading();
        let choose = [Button::Down, Button::Right, Button::Right, Button::Confirm];
        press(&mut playing, &choose);
        assert_eq!(
            playing.choice(),
            Some((Choice::Timer, timer::CHOICES.len()))
        );
        for _ in &timer::CHOICES {
            playing.press(Button::Up);
        }
        playing.press(Button::Confirm);
        assert_eq!(
            (playing.choice(), playing.chosen(Choice::Timer)),
            (None, Some(0))
        );
        let start = Instant::now();
        let mut at = |minutes: u64, position| {
            let now = start + Duration::from_secs(60 * minutes);
            playing.take(Report::Reached(1, position), now);
            playing.is_playing()
        };
        assert!(at(0, 30.0));
        assert!(at(14, 40.0));
        assert!(!at(15, 45.0));
        assert_eq!(heard(&playing), Some((0, 35)));
        assert_eq!(playing.chosen(Choice::Timer), Some(timer::CHOICES.len()));
    }

    #[test]
    fn a_seek_in_a_pause_neither_counts_for_the_timer_nor_starts_the_book() {
        let mut playing = reading();
        playing.choose(Choice::Timer, 0);
        let start = Instant::now();
        let after = |minutes: u64| start + Duration::from_secs(60 * minutes);
        playing.take(Report::Reached(1, 30.0), after(0));
        playing.toggle();
        for minutes in [1, 60, 120] {
            playing.obey(Command::Previous);
            playing.take(Report::Reached(1, 15.0), after(minutes));
            assert!(!playing.is_playing());
        }
        playing.toggle();
        playing.take(Report::Reached(1, 16.0), after(180));
        assert!(playing.is_playing());
        let wait = playing.listening().and_then(Listening::wait);
        assert_eq!(wait, Some(Duration::from_secs(15 * 60)));
    }

    #[test]
    fn a_step_out_of_a_chapter_is_not_its_end() {
        let mut playing = reading();
        playing.choose(Choice::Timer, timer::CHOICES.len() - 1);
        playing.take(Report::Reached(1, 49.0), Instant::now());
        playing.toggle();
        playing.obey(Command::Next);
        playing.take(Report::Reached(1, 79.0), Instant::now());
        assert!(!playing.is_playing());
        playing.toggle();
        playing.take(Report::Reached(1, 79.5), Instant::now());
        assert!(playing.is_playing());
        hear(&mut playing, 2, 0.0);
        assert!(!playing.is_playing());
    }

    #[test]
    fn a_book_that_fails_goes_on_from_the_last_place_that_was_heard() {
        let mut playing = reading();
        playing.take(Report::Reached(1, 99.0), Instant::now());
        // The second file cannot be read.
        playing.take(Report::Started(2), Instant::now());
        playing.take(Report::Failed(2), Instant::now());
        playing.take(Report::Ended(2), Instant::now());
        assert!(!playing.is_playing());
        assert_eq!(heard(&playing), Some((0, 99)));
        playing.toggle();
        assert_eq!(
            (heard(&playing), playing.is_playing()),
            (Some((0, 99)), true)
        );
        // Then the drive is taken away, twice.
        for _ in 0..2 {
            let ticket = (1..20).find(|&it| playing.is_at(it)).unwrap_or_default();
            hear(&mut playing, ticket, 60.0);
            playing.take(Report::Failed(ticket), Instant::now());
            playing.take(Report::Started(ticket + 1), Instant::now());
            playing.take(Report::Failed(ticket + 1), Instant::now());
            playing.take(Report::Ended(ticket + 1), Instant::now());
            assert!(!playing.is_playing());
            playing.toggle();
            assert_eq!(heard(&playing), Some((0, 60)));
        }
    }

    #[test]
    fn a_book_whose_files_changed_is_read_as_it_was() {
        let mut playing = reading();
        let other = Book::new(Vec::new());
        playing.learn_book("a", Arc::new(other));
        assert_eq!(playing.chapters(), 3);
    }

    #[test]
    fn a_book_that_is_given_up_is_not_remembered() {
        let mut playing = reading();
        playing.take_errands();
        playing.give_up("other");
        assert!(playing.is_playing());
        playing.give_up("a");
        assert!(playing.song().is_none() && playing.bookmark().is_none());
        let errands = playing.take_errands();
        assert!(!errands.iter().any(|it| matches!(it, Errand::Keep(..))));
        assert!(errands.contains(&Errand::Play(Order::Stop)));
    }

    #[test]
    fn a_book_is_remembered_and_gives_way_to_the_music() {
        let mut playing = reading();
        playing.take_errands();
        playing.take(Report::Reached(1, 30.0), Instant::now());
        playing.play(Queue::new(vec![track("song")], 0));
        let errands = playing.take_errands();
        let Some(Errand::Keep(id, bookmark)) = errands.first() else {
            panic!("the place is lost");
        };
        assert_eq!((&**id, bookmark.speed), ("a", 1.5));
        assert_eq!(bookmark.place.at, Duration::from_secs(30));
        assert!(errands.contains(&Errand::Play(Order::Speed(1.0))));
        assert!(playing.listening().is_none());
    }

    #[test]
    fn a_book_that_ended_is_finished_and_starts_over() {
        let mut playing = reading();
        playing.go_to(1, Duration::from_secs(99));
        let ticket = (1..10).find(|&it| playing.is_at(it)).unwrap_or_default();
        playing.take(Report::Reached(ticket, 99.0), Instant::now());
        playing.take_errands();
        playing.take(Report::Ended(ticket), Instant::now());
        let errands = playing.take_errands();
        let is_finished = |it: &Errand| matches!(it, Errand::Keep(_, it) if it.place.is_finished);
        assert!(errands.iter().any(is_finished));
        playing.toggle();
        assert_eq!(heard(&playing), Some((0, 0)));
        assert!(playing.is_playing());
    }
}
