//! What the window holds: what the listener has and what plays, the server that they
//! link, the threads that work for them, and who holds which button.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use bathynomos_audio_core::book::{Book, Bookmark};
use bathynomos_audio_core::directory::{Directory, Suggestion};
use bathynomos_audio_core::downloads::{Downloads, Progress};
use bathynomos_audio_core::library::{Album, Kind, Song};
use bathynomos_audio_core::listing;
use bathynomos_audio_core::lyrics::Lyrics;
use bathynomos_audio_core::podcasts::Podcast;
use bathynomos_audio_core::server::account::{self, Account, Found};
use bathynomos_audio_core::server::feeds;
use bathynomos_audio_core::server::scoped::scope_of;
use bathynomos_audio_core::server::{self, Error, Stop, Trouble};
use bathynomos_controller::buttons::Button;
use bathynomos_controller::{Hand, Heard};
use bathynomos_design::navigation::Direction;
use bathynomos_design::text_entry::{Arrangement, Input};
use bathynomos_kit::activity::{self, Item, ItemDetails, Journal, SessionDetails, Spent};
use bathynomos_kit::bathynomos;
use bathynomos_kit::mounts::Access;
use bathynomos_kit::network::MobileData;
use bathynomos_kit::servers::{Account as _, Linked, Servers};
use bathynomos_kit::worker::Worker;
use bathynomos_kit::{files, http};
use bathynomos_kit_ui::keyboard::{self, Letters};
use jiff::Timestamp;
use jiff::tz::TimeZone;
use serde::Serialize;
use serde::de::DeserializeOwned;
use tracing::{error, info, warn};

use crate::books::Books;
use crate::browsing::{self, Browsing, Leaf, Section, Start, Suggested};
use crate::covers::Covers;
use crate::hearing::{self, Hearing};
use crate::held::{Act, Held};
use crate::linking::{Linking, Number, Wish};
use crate::listening::{HASTE, Listening};
use crate::marks;
use crate::options::Deed;
use crate::playback::Order;
use crate::player::{Player, Report};
use crate::playing::{self, Errand, Playing, Sign, direction_of};
use crate::plays::Plays;
use crate::queue::Queue;
use crate::records::Card;
use crate::session::{Command, Session};
use crate::sources::{Kept, Place, Sources, ToRead, Told};
use crate::teller::Teller;
use crate::track::Track;

/// The files that are kept: a song of each album that was played, and where the
/// listener put the letters of the keyboard.
const PLAYED: &str = "played.json";
const LETTERS: &str = "letters.json";
/// Where the listener is in each book, and how fast it goes.
const BOOKS: &str = "books.json";
/// The songs of the drives in the list of the listener.
const LIST: &str = "list.json";
/// How many times each song was heard, and how the listener looks through the music.
const PLAYS: &str = "plays.json";
const LOOKS: &str = "looks.json";
/// The directory of what was heard.
const ACTIVITY: &str = "activity";
/// What the server is still to be told.
const OWED: &str = "owed";

/// How long a server that does not answer is left alone.
const RETRY_AFTER: Duration = Duration::from_secs(30);
/// How often it is asked again for what is waited for.
const ASKED_EVERY: Duration = Duration::from_secs(2);

/// What the threads tell.
pub enum News {
    Player(Report),
    Words(Track, Option<Lyrics>),
    /// The chapters of the book that this identifies were read in its files, or in some of
    /// them.
    Book(String, Book, bool),
    /// Where the listener stopped in the books of a server.
    Stops(Vec<Stop>),
    Sources(Told),
    /// Some went on, or ended.
    Downloads,
    Found(Number, http::Result<Found>),
    SignedIn(Number, server::Result<Account>),
    /// The podcasts that a directory has under some words.
    Suggested(Number, http::Result<Vec<Suggestion>>),
    Podcast(Sought, http::Result<Box<Podcast>>),
}

/// How the listener asked for a podcast.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Sought {
    /// They typed its address.
    Typed(Number),
    /// They chose the one at this address, among those that were found.
    Suggested(String),
}

/// What the listener is asked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Question {
    Quit,
    /// Of the server at this place.
    SignOut(usize),
    /// Whether to remove some downloads.
    Removal,
    /// Whether the system may be asked to open the drives to the application.
    Drives,
    /// Whether to stop following a podcast.
    LeavePodcast,
    /// Whether to remove what was written down of what was heard.
    EraseHistory,
}

/// What a finger can touch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    Browsing(browsing::Target),
    Playing(playing::Target),
    /// To the question.
    Answer(usize),
}

/// What the listener has just done, and does not see.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Notice {
    Queued,
    Listed,
    Unlisted,
    DownloadStarted,
    DownloadCancelled,
    /// A podcast cannot be followed.
    NoPodcast,
}

/// Takes the news, from any thread.
pub type Tell = Arc<dyn Fn(News) + Send + Sync>;

struct Threads {
    player: Player,
    sources: Sources,
    downloads: Arc<Downloads>,
    reader: Worker,
    /// Reads the chapters: a long book does not hold back the words of a song.
    books: Worker,
    /// Writes the files that are kept.
    keeper: Worker,
    /// One for each server, by its owner. They stay as long as the application runs.
    tellers: HashMap<String, Teller>,
    journal: Journal,
    covers: Arc<Covers>,
    /// The number of the song that plays: the words of the others are not looked
    /// for any more.
    current: Arc<AtomicU64>,
    /// The directory of what is kept.
    kept_in: PathBuf,
    tell: Tell,
}

#[derive(Default)]
pub struct Stage {
    pub browsing: Browsing,
    pub playing: Playing,
    /// What plays is seen, and not what there is to play.
    is_on_player: bool,
    /// All that there is plays as soon as it is read, that of the server too.
    plays_all: bool,
    /// Grows each time that the records or the rows of the home change.
    edition: i32,
    /// The last edition of the downloads that is shown.
    copied: u64,
    /// Changes with how far the downloads are.
    kept_edition: i32,
    held: Held,
    threads: Option<Threads>,
    /// What there is on the drives is read.
    is_ready: bool,
    /// The book that is read now.
    read: Option<String>,
    /// The listener chose where to read, rather than to go on.
    is_elsewhere: bool,
    /// A server is still to give its music.
    awaits_server: bool,
    /// `None` before it starts.
    servers: Option<Servers<Account>>,
    /// The songs of the drives that the listener put in their list, the last one first.
    list: Vec<String>,
    /// Why some servers do not give their music, by their owners.
    troubles: HashMap<String, Trouble>,
    linking: Option<Linking>,
    hearing: Hearing,
    /// The listener does not have their history kept.
    keeps_no_history: bool,
    letters: Option<Letters>,
    /// The listener is asked, and is on the button that does it.
    question: Option<(Question, bool)>,
    /// The songs whose downloads they are asked about.
    to_remove: HashSet<String>,
    /// The shelf of the podcast that they are asked about.
    to_leave: Option<String>,
    /// That of the podcast to show as soon as it is there.
    to_show: Option<String>,
    has_left: bool,
    /// The system only lets the application read the drives as this tells.
    access: Option<Access>,
    /// Opens the page of the updates of the application.
    show_updates: Option<fn()>,
    /// Whether the downloads may use it. `None` where nothing is billed by the byte.
    mobile_data: Option<bool>,
    /// Where the covers of the server are kept, if they are.
    kept_covers: Option<Arc<bathynomos_kit::covers::Covers>>,
    /// A drive was plugged in that the application may not read. The listener is
    /// asked once they see the home.
    has_closed_drive: bool,
    session: Session,
    nudges: Vec<Option<Direction>>,
    notice: Option<Notice>,
}

impl Stage {
    /// Starts the threads, which end with this. What lasts is kept in a directory.
    /// `language` tells where the letters of the keyboard are at first.
    pub fn start(
        &mut self,
        place: Place,
        kept_in: PathBuf,
        downloads: Arc<Downloads>,
        language: &str,
        tell: Tell,
    ) -> anyhow::Result<Arc<Covers>> {
        self.browsing = Browsing::new(kept(&kept_in.join(PLAYED)).unwrap_or_default());
        self.browsing.offer_drives(self.may_read_drives().is_some());
        self.browsing.offer_updates(self.offers_updates());
        self.browsing.open_music(
            kept(&kept_in.join(PLAYS)).unwrap_or_default(),
            kept(&kept_in.join(LOOKS)).unwrap_or_default(),
        );
        self.browsing.offer_history(bathynomos::allows_history());
        self.browsing.offer_mobile_data(self.mobile_data.is_some());
        let servers = Servers::<Account>::open(kept_in.join(account::KEPT));
        self.awaits_server = !servers.all().is_empty();
        self.letters = Some(Letters::open(kept_in.join(LETTERS), language));
        self.browsing.open_books(Books::open(&kept_in.join(BOOKS))?);
        self.list = kept(&kept_in.join(LIST)).unwrap_or_default();
        let owners: Vec<_> = servers.all().iter().map(|it| it.account.owner()).collect();
        if let Some(kept) = &self.kept_covers
            && servers.are_all()
        {
            let owners = owners.iter().map(String::as_str);
            let owners: Vec<&str> = owners.chain([feeds::OWNER]).collect();
            // Those of a listener who has left.
            if let Err(error) = kept.remove_others(&owners) {
                warn!(%error, "covers that nobody sees are left on this device");
            }
        }
        let covers = Arc::new(Covers::open()?);
        let mut tellers = HashMap::new();
        for owner in owners {
            let teller = Teller::open(owed_in(&kept_in, &owner))?;
            tellers.insert(owner, teller);
        }
        let to_read = servers.all().iter().map(|it| ToRead {
            listed: tellers[&it.account.owner()].listed(),
            account: it.account.clone(),
        });
        let to_read = to_read.collect();
        let journal = Journal::open(kept_in.join(ACTIVITY))?;
        self.keeps_no_history = !journal.is_kept();
        let reports = Arc::clone(&tell);
        downloads.watch(move || reports(News::Downloads));
        // The process may have them since a window before this one.
        downloads.be(servers.all().iter().map(|it| &it.account));
        self.servers = Some(servers);
        self.show_servers();
        self.browsing.follow(downloads.copies().clone());
        let reports = Arc::clone(&tell);
        let player = Player::new(&[], move |report| reports(News::Player(report)))?;
        let told = Arc::clone(&tell);
        let told = Arc::new(move |news| told(News::Sources(news)));
        self.threads = Some(Threads {
            player,
            sources: Sources::open(
                place,
                to_read,
                self.list.clone(),
                Kept {
                    copies: downloads.copies().clone(),
                    keys: downloads.keys().clone(),
                    feeds: Arc::clone(downloads.feeds()),
                    covers: self.kept_covers.clone(),
                },
                RETRY_AFTER,
                told,
            )?,
            downloads,
            reader: Worker::new("songs")?,
            books: Worker::new("books")?,
            keeper: Worker::new("files")?,
            tellers,
            journal,
            covers: Arc::clone(&covers),
            current: Arc::default(),
            kept_in,
            tell,
        });
        Ok(covers)
    }

    /// The system only lets the application read the drives as this tells: to call
    /// before [`Self::start`].
    pub fn limit_drives(&mut self, access: Access) {
        self.access = Some(access);
    }

    /// The settings lead to the updates of the application, which `show` opens.
    pub fn offer_updates(&mut self, show: fn()) {
        self.show_updates = Some(show);
    }

    /// The settings tell whether the downloads may use mobile data. To call before
    /// [`Self::start`].
    pub fn offer_mobile_data(&mut self, is_allowed: bool) {
        self.mobile_data = Some(is_allowed);
    }

    pub fn kept_edition(&self) -> i32 {
        self.kept_edition
    }

    /// What the disk has left for the downloads, in bytes.
    pub fn free_space(&self) -> u64 {
        let threads = self.threads.as_ref();
        threads.map_or(0, |it| it.downloads.copies().free_space())
    }

    pub fn mobile_data(&self) -> Option<bool> {
        self.mobile_data
    }

    /// Keeps the covers of the server on the device. To call before it starts.
    pub fn keep_covers(&mut self, kept: Arc<bathynomos_kit::covers::Covers>) {
        self.kept_covers = Some(kept);
    }

    pub fn offers_updates(&self) -> bool {
        self.show_updates.is_some()
    }

    /// Whether the application may read the drives. `None` where all may, or where
    /// nobody can be asked.
    pub fn may_read_drives(&self) -> Option<bool> {
        let access = self.access.filter(|access| access.ask.is_some());
        access.map(|access| access.is_given)
    }

    /// Tells the system what plays, from now on.
    pub fn follow_with(&mut self, session: Session) {
        self.session = session;
    }

    /// Does what the system asks of what plays.
    pub fn command(&mut self, command: Command) {
        self.playing.obey(command);
        self.obey();
    }

    pub fn hand(&self) -> Hand {
        self.held.hand()
    }

    /// Whether what plays is seen, and not what there is to play.
    pub fn is_on_player(&self) -> bool {
        self.is_on_player
    }

    /// Changes each time that the records or the rows of the home do.
    pub fn edition(&self) -> i32 {
        self.edition
    }

    pub fn is_ready(&self) -> bool {
        self.is_ready
    }

    /// Whether what the server has is still to come.
    pub fn awaits_server(&self) -> bool {
        self.awaits_server
    }

    /// In the order in which they were linked.
    pub fn servers(&self) -> &[Linked<Account>] {
        self.servers.as_ref().map_or(&[], Servers::all)
    }

    /// Why the server of this owner does not give its music.
    pub fn trouble(&self, owner: &str) -> Option<Trouble> {
        self.troubles.get(owner).copied()
    }

    pub fn linking(&self) -> Option<&Linking> {
        self.linking.as_ref()
    }

    /// What the listener is asked, and whether they are about to accept.
    pub fn question(&self) -> Option<(Question, bool)> {
        self.question
    }

    /// How many downloads the listener is asked about.
    pub fn removed(&self) -> usize {
        self.to_remove.len()
    }

    pub fn has_left(&self) -> bool {
        self.has_left
    }

    pub fn learn(&mut self, news: News) {
        match news {
            News::Player(report @ Report::Started(_)) => {
                info!("a song starts");
                self.playing.take(report, Instant::now());
                self.remember();
                // The queue may have lost this song meanwhile, and play no more.
                let song = self.playing.song().filter(|_| !self.playing.has_ended());
                let heard = song.map(|song| self.hearing.start(song, Timestamp::now()));
                self.tell(heard.into_iter().flatten());
                self.settle();
            }
            News::Player(report) => {
                self.playing.take(report, Instant::now());
                let heard = match report {
                    Report::Reached(ticket, place) if self.playing.is_at(ticket) => {
                        let listening = self.playing.listening();
                        let speed = listening.map_or(1.0, Listening::speed);
                        self.hearing.reach(place, speed, Timestamp::now())
                    }
                    _ if self.playing.has_ended() => self.hearing.stop(),
                    _ => None,
                };
                self.tell(heard);
            }
            News::Words(track, words) => self.playing.learn(&track, words),
            News::Book(id, book, is_whole) => {
                let book = Arc::new(book);
                self.playing.learn_book(&id, Arc::clone(&book));
                self.browsing.learn_book(id, book, is_whole);
                self.edition += 1;
            }
            News::Stops(stops) => {
                self.browsing.learn_stops(stops);
                self.follow_stops();
            }
            News::Sources(Told::Records {
                records,
                awaits_server,
            }) => {
                self.is_ready = true;
                self.awaits_server = awaits_server;
                let is_whole = !awaits_server && !records.albums().is_empty();
                if is_whole && self.plays_all {
                    self.play(Queue::new(records.all(), 0));
                }
                self.browsing.renew(*records);
                self.know_covers();
                self.follow_stops();
                self.show_followed();
                self.hand_list();
                self.edition += 1;
            }
            News::Sources(Told::Drives { are_plugged }) => {
                self.has_closed_drive = are_plugged && self.may_read_drives() == Some(false);
                if !are_plugged && matches!(self.question, Some((Question::Drives, _))) {
                    self.question = None;
                }
            }
            News::Sources(Told::Server(owner, trouble)) => self.learn_trouble(&owner, trouble),
            News::Downloads => {
                self.follow_downloads();
                #[cfg(target_os = "android")]
                self.keep_downloading();
            }
            News::Found(number, found) => {
                if let Some(linking) = &mut self.linking {
                    linking.learn_found(number, found);
                }
            }
            News::SignedIn(number, account) => self.learn_account(number, account),
            News::Suggested(number, found) => self.learn_suggested(number, found),
            News::Podcast(sought, found) => self.learn_podcast(&sought, found),
        }
        self.obey();
    }

    fn know_covers(&self) {
        if let Some(threads) = &self.threads {
            // What plays may be gone, and is still seen.
            let queue = self.playing.queue().songs();
            let tracks = self.browsing.records().tracks().chain(queue);
            let suggested = self.browsing.suggested().iter().map(|it| &it.face);
            threads.covers.know(tracks.chain(suggested));
        }
    }

    fn learn_suggested(&mut self, number: Number, found: http::Result<Vec<Suggestion>>) {
        let trouble = match &found {
            Ok(found) if found.is_empty() => Some(Trouble::NoServer),
            Ok(_) => None,
            Err(error) => Some(error.into()),
        };
        let linking = self.linking.as_mut();
        if !linking.is_some_and(|it| it.learn_podcasts(number, trouble)) {
            return;
        }
        self.linking = None;
        if let (Some(threads), Ok(found)) = (&self.threads, found) {
            let found = found.into_iter().map(|suggestion| Suggested {
                face: threads.sources.face_of(&suggestion),
                suggestion,
            });
            self.browsing.suggest(found.collect());
        }
        self.know_covers();
        self.edition += 1;
    }

    fn learn_podcast(&mut self, sought: &Sought, found: http::Result<Box<Podcast>>) {
        let is_awaited = match sought {
            Sought::Typed(number) => {
                let trouble = found.as_ref().err().map(Trouble::from);
                let linking = self.linking.as_mut();
                let is_done = linking.is_some_and(|it| it.learn_podcasts(*number, trouble));
                if is_done {
                    self.linking = None;
                }
                is_done
            }
            Sought::Suggested(address) => self.browsing.end_adding(address),
        };
        // They gave up before it answered.
        if !is_awaited {
            return;
        }
        match (found, &self.threads) {
            (Ok(podcast), Some(threads)) => match threads.downloads.feeds().follow(*podcast) {
                Ok(shelf) => {
                    threads.sources.show_podcasts();
                    self.to_show = Some(shelf);
                }
                Err(error) => {
                    error!(%error, "a podcast is not followed");
                    self.notice = Some(Notice::NoPodcast);
                }
            },
            (Err(_), _) => self.notice = Some(Notice::NoPodcast),
            (Ok(_), None) => {}
        }
    }

    /// Shows the podcast that was just added, once it is there.
    fn show_followed(&mut self) {
        let shelf = self.to_show.take();
        self.to_show = shelf.filter(|shelf| !self.browsing.show_podcast(shelf));
    }

    fn find_podcast(&self, sought: Sought, address: String) {
        if let Some(threads) = &self.threads {
            let feeds = Arc::clone(threads.downloads.feeds());
            threads.link(move || News::Podcast(sought, feeds.find(&address).map(Box::new)));
        }
    }

    fn leave_podcast(&mut self) {
        let Some(shelf) = self.to_leave.take() else {
            return;
        };
        let is_of_it = |song: &Song| song.shelf == shelf;
        let song = self.playing.song().map(Track::song);
        if song.is_some_and(is_of_it) {
            self.playing.play(Queue::default());
            let heard = self.hearing.stop();
            self.tell(heard);
        }
        let Some(threads) = &self.threads else {
            return;
        };
        if let Some(podcast) = feeds::podcast_of(&shelf)
            && let Err(error) = threads.downloads.feeds().leave(podcast)
        {
            warn!(%error, "a podcast that was left is still kept");
        }
        // Those that are still to be copied too.
        let songs = threads.downloads.copies().all().into_iter();
        let songs = songs.map(|it| it.song).filter(is_of_it).map(|it| it.id);
        threads.downloads.remove(songs.collect());
        threads.sources.show_podcasts();
        self.follow_downloads();
    }

    fn learn_account(&mut self, number: Number, account: server::Result<Account>) {
        match (&mut self.linking, account) {
            (Some(linking), account) if linking.awaits(number) => {
                if let Some(account) = linking.learn_account(number, account) {
                    self.link(account);
                    self.linking = None;
                    self.browsing.go_home();
                }
            }
            // They gave up before the server let them in.
            (_, Ok(account)) => {
                if let Some(threads) = &mut self.threads {
                    threads.leave(account);
                }
            }
            (_, Err(_)) => {}
        }
    }

    fn learn_trouble(&mut self, owner: &str, trouble: Option<Trouble>) {
        if self.account(owner).is_none() {
            return;
        }
        if let Some(trouble) = trouble {
            self.troubles.insert(owner.to_owned(), trouble);
            self.show_servers();
            return;
        }
        self.troubles.remove(owner);
        self.show_servers();
        if let Some(threads) = &self.threads {
            threads.downloads.resume(owner);
        }
        self.settle();
        self.find_stops(owner);
    }

    /// Tells the servers what they could not be told before.
    fn settle(&mut self) {
        for linked in self.servers.iter().flat_map(Servers::all) {
            let account = linked.account.clone();
            if let Some(threads) = &mut self.threads {
                let keys = threads.downloads.keys().clone();
                if let Some(teller) = threads.teller(&account.owner()) {
                    teller.settle(move || account.open(&keys));
                }
            }
        }
    }

    fn account(&self, owner: &str) -> Option<&Account> {
        let mut accounts = self.servers().iter().map(|it| &it.account);
        accounts.find(|account| account.owner() == owner)
    }

    pub fn hear(&mut self, heard: Heard) -> Vec<Act> {
        let acts = self.held.hear(heard);
        self.follow(&acts);
        acts
    }

    pub fn let_keys_go(&mut self) {
        let acts = self.held.let_keys_go();
        self.type_in(Input::ReleaseAll);
        self.follow(&acts);
    }

    /// A finger chooses this, or asks for its options.
    pub fn touch(&mut self, target: Target, button: Button) {
        let is_there = match target {
            _ if self.linking.is_some() => false,
            Target::Answer(place) => match &mut self.question {
                Some((_, is_on_it)) => {
                    *is_on_it = place > 0;
                    true
                }
                None => false,
            },
            _ if self.question.is_some() => false,
            Target::Browsing(target) => !self.is_on_player && self.browsing.point(target),
            Target::Playing(target) => self.is_on_player && self.playing.point(target),
        };
        if is_there {
            self.press(button);
        }
    }

    /// Does what a button does.
    pub fn press(&mut self, button: Button) {
        self.follow(&[Act::Press(button)]);
    }

    /// The gesture of the system goes back: the other pages of the menu lead to the
    /// home. False from there, where there is nothing to go back to.
    pub fn go_back(&mut self) -> bool {
        if self.is_home_seen() {
            return false;
        }
        if self.is_browsed() && self.browsing.is_page_seen() {
            self.browsing.go_home();
            self.obey();
        } else {
            self.press(Button::Back);
        }
        true
    }

    /// Shows what plays, if it is not seen already.
    pub fn go_to_player(&mut self) {
        if !self.is_on_player {
            self.press(Button::Action);
        }
    }

    /// A finger asks to quit, among the settings.
    pub fn ask_to_quit(&mut self) {
        if self.question.is_none() && self.browsing.is_on_settings() {
            self.question = Some((Question::Quit, false));
        }
    }

    /// Stops the song that plays, or goes on with it.
    pub fn toggle(&mut self) {
        self.playing.toggle();
        self.obey();
    }

    /// Goes to the next song or chapter.
    pub fn skip(&mut self) {
        self.playing.skip();
        self.obey();
    }

    /// Goes on with what the home tells about, over its rows.
    pub fn resume(&mut self) {
        if !self.is_browsed() {
            return;
        }
        match self.browsing.lead() {
            Some(Card::Book(book) | Card::Episode(book)) => self.listen(book, Start::Resume),
            Some(Card::Album(album)) => self.resume_album(album),
            Some(Card::Podcast(podcast)) => match self.browsing.next_episode(podcast) {
                Some(episode) => self.listen(episode, Start::Resume),
                None => return,
            },
            Some(Card::FindPodcast) => {
                self.linking = Some(Linking::of_podcast(self.arrangement()));
            }
            Some(Card::Artist(_)) | None => return,
        }
        self.obey();
    }

    fn resume_album(&mut self, album: usize) {
        let song = self.playing.song();
        let song = song.filter(|_| self.playing.listening().is_none());
        let playing = song.and_then(|song| self.browsing.records().album_of(&song.song().id));
        if playing == Some(album) {
            self.is_on_player = true;
            if !self.playing.is_playing() {
                self.playing.toggle();
            }
        } else {
            self.play(self.browsing.queue_from_last(album));
        }
    }

    /// Whether the song that plays is in the listener's list.
    pub fn is_song_listed(&self) -> bool {
        let song = self.song_here();
        song.is_some_and(|song| self.browsing.records().is_in_list(song))
    }

    /// The song that plays, as it is known now: a drive that has it too may have come.
    fn song_here(&self) -> Option<&Track> {
        let song = self.playing.song()?;
        let here = self.browsing.records().find_twin(&song.song().id);
        here.or(Some(song))
    }

    /// A finger is on this part of the bar of the song that plays, from 0 to 1, or has
    /// just left it.
    pub fn slide(&mut self, part: f64, has_left: bool) {
        self.playing.slide(part);
        if has_left {
            self.playing.arrive();
        }
        self.obey();
    }

    /// The system took the finger away: the song stays where it is.
    pub fn cancel_slide(&mut self) {
        self.playing.cancel_slide();
    }

    /// Gives the on-screen keyboard what happens, if it is there.
    pub fn type_in(&mut self, input: Input) {
        let now = self.held.now_ms();
        let Some(linking) = &mut self.linking else {
            return;
        };
        match linking.type_in(now, input) {
            None => {}
            Some(Wish::Nudge(direction)) => self.nudges.push(direction),
            Some(Wish::Leave) => self.linking = None,
            Some(Wish::Arrange(arrangement)) => {
                if let Some(letters) = &mut self.letters {
                    letters.arrange(arrangement);
                }
            }
            Some(Wish::Find { number, address }) => {
                if let Some(threads) = &self.threads {
                    threads
                        .link(move || News::Found(number, account::find(&address, &http::agent())));
                }
            }
            Some(Wish::FindPodcast { number, words }) if is_address(&words) => {
                self.find_podcast(Sought::Typed(number), words);
            }
            Some(Wish::FindPodcast { number, words }) => {
                if let Some(threads) = &self.threads {
                    threads
                        .link(move || News::Suggested(number, Directory::default().find(&words)));
                }
            }
            Some(Wish::SignIn {
                number,
                found,
                name,
                password,
            }) => {
                if let Some(threads) = &self.threads {
                    threads.link(move || {
                        News::SignedIn(
                            number,
                            account::sign_in(&found, &name, &password, &http::agent()),
                        )
                    });
                }
            }
        }
    }

    /// Whether [`Self::tick`] has something to do later.
    pub fn is_ticking(&self) -> bool {
        self.held.is_ticking() || self.typing_deadline_ms().is_some()
    }

    /// Repeats the button that is held. False when nothing happened.
    pub fn tick(&mut self) -> bool {
        let acts = self.held.tick();
        self.follow(&acts);
        let deadline = self.typing_deadline_ms();
        let is_due = deadline.is_some_and(|deadline| deadline <= self.held.now_ms());
        if is_due {
            self.type_in(Input::Tick);
        }
        is_due || !acts.is_empty()
    }

    fn typing_deadline_ms(&self) -> Option<u64> {
        self.linking.as_ref()?.deadline_ms()
    }

    /// Where the listener found nothing; `None` for a button that does nothing.
    pub fn take_nudges(&mut self) -> Vec<Option<Direction>> {
        std::mem::take(&mut self.nudges)
    }

    pub fn take_notice(&mut self) -> Option<Notice> {
        self.notice.take()
    }

    /// Puts songs at the start of the list, one after the other, or takes them out.
    /// The servers keep the list, but for the songs that none of them has.
    fn put_in_list(&mut self, tracks: &[Track], is_in: bool) {
        let list = self.list.clone();
        let mut told = Vec::new();
        for track in tracks {
            let id = &track.song().id;
            let songs = self.browsing.records().on_servers(track);
            self.list.retain(|it| it == id || !songs.contains(it));
            let songs = match is_in {
                true => self.first_to_list(&songs).into_iter().collect(),
                false => songs,
            };
            listing::put_in(&mut self.list, id, is_in && songs.is_empty());
            told.extend(songs);
        }
        for linked in self.servers.iter().flat_map(Servers::all) {
            let owner = linked.account.owner();
            let theirs = told.iter().filter(|song| scope_of(song) == Some(&*owner));
            let theirs: Vec<_> = theirs.cloned().collect();
            let Some(threads) = self.threads.as_mut().filter(|_| !theirs.is_empty()) else {
                continue;
            };
            let keys = threads.downloads.keys().clone();
            if let Some(teller) = threads.teller(&owner) {
                for song in &theirs {
                    let (account, keys) = (linked.account.clone(), keys.clone());
                    teller.put_in_list(move || account.open(&keys), song, is_in);
                }
            }
            threads.sources.put_in_list(owner, theirs, is_in);
        }
        if self.list != list {
            self.keep_list();
        }
    }

    fn keep_list(&self) {
        if let Some(threads) = &self.threads {
            threads.keep(LIST, Some(self.list.clone()));
            threads.sources.show_list(self.list.clone());
        }
    }

    /// The one of the first server that takes it, among what the servers call a song.
    fn first_to_list(&self, songs: &[String]) -> Option<String> {
        let owners = self.servers().iter().map(|it| it.account.owner());
        let mut owners = owners.filter(|owner| {
            let trouble = self.trouble(owner);
            !trouble.is_some_and(Trouble::is_of_account)
        });
        owners.find_map(|owner| {
            let mut songs = songs.iter();
            songs.find(|song| scope_of(song) == Some(&*owner)).cloned()
        })
    }

    /// Gives the servers the songs of the list that they turn out to have.
    fn hand_list(&mut self) {
        let records = self.browsing.records();
        let songs = self
            .list
            .iter()
            .rev()
            .filter_map(|song| records.find_twin(song));
        let theirs = songs.filter(|track| !records.on_servers(track).is_empty());
        let theirs: Vec<_> = theirs.cloned().collect();
        if !theirs.is_empty() {
            self.put_in_list(&theirs, true);
        }
    }

    fn follow(&mut self, acts: &[Act]) {
        for act in acts {
            match (*act, self.question) {
                (Act::Release(button), _) => {
                    self.playing.release(button);
                    self.type_in(Input::Released(keyboard::key(button)));
                }
                (Act::Press(button), _) if self.linking.is_some() => {
                    self.type_in(Input::Pressed(keyboard::key(button)));
                }
                (Act::Press(button), Some((question, is_on_it))) => {
                    self.answer(button, question, is_on_it);
                }
                // The keyboard repeats by itself what is held.
                (Act::Repeat(_), _) if self.linking.is_some() => {}
                (Act::Repeat(_), Some(_)) => {}
                (Act::Press(Button::Action), None)
                    if !self.is_on_player
                        && self.browsing.options().is_none()
                        && self.browsing.panel().is_none() =>
                {
                    if self.playing.song().is_some() {
                        self.is_on_player = true;
                    } else {
                        self.nudges.push(None);
                    }
                }
                (Act::Press(button), None) if self.is_on_player => self.playing.press(button),
                (Act::Repeat(repeat), None) if self.is_on_player => self.playing.repeat(repeat),
                (Act::Press(button), None) => {
                    if button == Button::Confirm && self.browsing.repeats() {
                        self.held.repeat();
                    }
                    self.browsing.press(button);
                }
                (Act::Repeat(repeat), None) => self.browsing.repeat(repeat.button),
            }
            for sign in self.playing.take_signs() {
                match sign {
                    Sign::Nudge(direction) => self.nudges.push(direction),
                    Sign::Leave => self.is_on_player = false,
                    Sign::List => {
                        if let Some(song) = self.song_here().cloned() {
                            self.put_in_list(&[song], !self.is_song_listed());
                        }
                    }
                }
            }
            for sign in self.browsing.take_signs() {
                match sign {
                    browsing::Sign::Nudge(direction) => self.nudges.push(direction),
                    browsing::Sign::Leave => self.question = Some((Question::Quit, false)),
                    browsing::Sign::AnotherServer => self.ask_for_server(self.servers().len()),
                    browsing::Sign::Server(place) if self.is_refused(place) => {
                        self.ask_for_server(place);
                    }
                    browsing::Sign::Server(place) | browsing::Sign::SignOut(place) => {
                        self.question = Some((Question::SignOut(place), false));
                    }
                    browsing::Sign::Drives => self.ask_for_drives(),
                    browsing::Sign::MobileData => self.toggle_mobile_data(),
                    browsing::Sign::Updates => {
                        if let Some(show) = self.show_updates {
                            show();
                        }
                    }
                    browsing::Sign::History => self.toggle_history(),
                    browsing::Sign::EraseHistory => {
                        self.question = Some((Question::EraseHistory, false));
                    }
                    browsing::Sign::Looked => {
                        self.edition += 1;
                        if let Some(threads) = &self.threads {
                            threads.keep(LOOKS, Some(self.browsing.looks().clone()));
                        }
                    }
                    browsing::Sign::Fill => self.fill(),
                    browsing::Sign::Chapters(book) => self.read_chapters(book),
                    browsing::Sign::Opened(book) => {
                        let book = self.browsing.records().readings().get(book);
                        let owner = book.and_then(|book| scope_of(&book.id)).map(str::to_owned);
                        self.find_stops(owner.as_deref().unwrap_or_default());
                    }
                    browsing::Sign::FindPodcast => {
                        self.linking = Some(Linking::of_podcast(self.arrangement()));
                    }
                    browsing::Sign::AddPodcast(place) => {
                        let suggested = self.browsing.suggested().get(place);
                        if let Some(suggested) = suggested {
                            let address = suggested.suggestion.address.clone();
                            self.find_podcast(Sought::Suggested(address.clone()), address);
                        }
                    }
                    browsing::Sign::LeavePodcast(place) => {
                        let podcast = self.browsing.records().podcasts().get(place);
                        self.to_leave = podcast.map(|it| it.show.shelf.clone());
                        self.question = Some((Question::LeavePodcast, false));
                    }
                    browsing::Sign::Marked(book) => {
                        // Its place in the player would undo that.
                        let book = self.browsing.records().readings().get(book);
                        if let Some(id) = book.map(|book| book.id.clone()) {
                            self.playing.give_up(&id);
                            self.tell_stop(&id);
                        }
                        self.edition += 1;
                        self.write_bookmarks();
                    }
                }
            }
            if let Some(queue) = self.browsing.take_chosen() {
                self.play(queue);
            }
            if let Some((book, start)) = self.browsing.take_reading() {
                self.listen(book, start);
            }
            if let Some((rank, songs)) = self.browsing.take_added() {
                self.playing.add(rank, songs);
                self.notice = Some(Notice::Queued);
            }
            if let Some((song, is_in)) = self.browsing.take_listed() {
                self.put_in_list(&[song], is_in);
                self.notice = Some(if is_in {
                    Notice::Listed
                } else {
                    Notice::Unlisted
                });
            }
            if let Some((deed, songs)) = self.browsing.take_asked() {
                self.download(deed, songs);
            }
        }
        self.obey();
    }

    /// Copies these songs of the server, or undoes that.
    fn download(&mut self, deed: Deed, songs: Vec<Song>) {
        let Some(threads) = &self.threads else {
            return;
        };
        let copies = threads.downloads.copies();
        let notice = match deed {
            Deed::Start => {
                threads.downloads.add(songs);
                Notice::DownloadStarted
            }
            Deed::Cancel => {
                let songs = songs.into_iter();
                let pending =
                    songs.filter(|song| copies.progress([&*song.id]) != Some(Progress::Done));
                let pending = pending.map(|song| song.id).collect();
                threads.downloads.remove(pending);
                Notice::DownloadCancelled
            }
            Deed::Remove => {
                let songs = songs.into_iter();
                let asked = songs.filter(|song| copies.progress([&*song.id]).is_some());
                self.to_remove = asked.map(|song| song.id).collect();
                self.question = Some((Question::Removal, false));
                return;
            }
        };
        // The page tells it.
        let is_seen = match self.browsing.leaf() {
            Some(Leaf::Songs { focus, .. }) => focus.held().is_none(),
            Some(Leaf::Book { focus, .. }) => focus.held().is_none(),
            Some(Leaf::Podcast { focus, .. }) => focus.held().is_none(),
            Some(Leaf::Kept) => true,
            _ => self.browsing.section() == Section::Downloads,
        };
        if !is_seen {
            self.notice = Some(notice);
        }
        self.follow_downloads();
    }

    pub fn keeps_history(&self) -> bool {
        !self.keeps_no_history
    }

    fn toggle_history(&mut self) {
        let Some(threads) = &self.threads else {
            return;
        };
        self.keeps_no_history = !self.keeps_no_history;
        // What was heard while it was off stays out of it.
        self.hearing.forget_spent();
        threads.journal.set_kept(!self.keeps_no_history);
    }

    fn erase_history(&mut self) {
        if let Some(threads) = &self.threads {
            self.hearing.forget_spent();
            threads.journal.erase();
            threads.keep(PLAYS, None::<Plays>);
            self.browsing.forget_plays();
            self.edition += 1;
        }
    }

    fn toggle_mobile_data(&mut self) {
        let (Some(is_allowed), Some(threads)) = (&mut self.mobile_data, &self.threads) else {
            return;
        };
        *is_allowed = !*is_allowed;
        MobileData::new(&threads.kept_in).allow(*is_allowed);
        threads.downloads.allow_metered(*is_allowed);
    }

    /// Tells Android that there is something to copy. It is told again each time, as
    /// it may have refused, or stopped what it had started.
    #[cfg(target_os = "android")]
    fn keep_downloading(&self) {
        let underway = self.threads.as_ref().and_then(|it| it.downloads.underway());
        if underway.is_some() {
            bathynomos_kit_ui::transfers::keep(self.mobile_data.unwrap_or_default());
        }
    }

    /// Shows how far the downloads are.
    fn follow_downloads(&mut self) {
        let Some(threads) = &self.threads else {
            return;
        };
        let copies = threads.downloads.copies();
        self.browsing.show_kept(copies.all());
        self.kept_edition += 1;
        let edition = copies.edition();
        if self.copied != edition {
            self.copied = edition;
            let songs = copies.ids();
            threads.sources.follow_copies();
            let next = self.playing.queue().after();
            let next = next.map(|track| track.song().id.clone());
            let has_next = |songs: &[String]| next.as_ref().is_some_and(|it| songs.contains(it));
            let has_moved = has_next(self.browsing.downloaded()) != has_next(&songs);
            self.browsing.show_downloaded(songs);
            if has_moved {
                self.playing.find_next_again();
            }
            self.edition += 1;
        }
        self.browsing.renew_options();
    }

    /// Plays all that there is, album after album, as soon as it is read.
    pub fn play_all(&mut self) {
        self.plays_all = true;
    }

    fn play(&mut self, queue: Queue<Track>) {
        self.plays_all = false;
        self.playing.play(queue);
        self.is_on_player = true;
    }

    /// Looks for the chapters of the book at this place in its files.
    fn read_chapters(&self, place: usize) {
        let records = self.browsing.records();
        if let (Some(album), Some(threads)) = (records.readings().get(place), &self.threads) {
            threads.read_book(album.id.clone(), records.tracks_of(album));
        }
    }

    /// Reads the book at this place to the listener.
    fn listen(&mut self, place: usize, start: Start) {
        let records = self.browsing.records();
        let books = self.browsing.books();
        let Some(album) = records.readings().get(place) else {
            return;
        };
        let Some(book) = books.of(album) else {
            return;
        };
        self.is_on_player = true;
        let is_open = self
            .playing
            .listening()
            .is_some_and(|it| it.id() == album.id && it.book().is_same(book));
        let is_open = is_open && !self.playing.has_ended();
        if is_open && start == Start::Resume {
            if !self.playing.is_playing() {
                self.playing.toggle();
            }
            return;
        }
        let bookmark = books.bookmark(album);
        let from = match start {
            Start::Resume => bookmark.as_ref().map(|it| book.resume(&it.place)),
            Start::Beginning => None,
            Start::Chapter(chapter) => {
                let chapter = book.chapters().get(chapter);
                chapter.map(|chapter| (chapter.file, chapter.start))
            }
        };
        let from = from.unwrap_or_default();
        self.is_elsewhere = start != Start::Resume;
        if is_open {
            // The timer goes on.
            self.playing.read_from(from.0, from.1);
            return;
        }
        self.read_book(place, from);
    }

    /// Reads this book from a place in one of its files.
    fn read_book(&mut self, place: usize, from: (usize, Duration)) {
        let books = self.browsing.books();
        let records = self.browsing.records();
        let Some(album) = records.readings().get(place) else {
            return;
        };
        let Some(book) = books.of(album) else {
            return;
        };
        let speed = books.bookmark(album).map_or(1.0, |it| it.speed);
        let listening = Listening::new(album.id.clone(), Arc::clone(book), speed, from);
        let files = records.tracks_of(album);
        self.playing.listen(listening, files);
        if self.browsing.await_chapters(place) {
            self.read_chapters(place);
        }
    }

    fn keep_book(&mut self, id: &str, mut bookmark: Bookmark) {
        let mut books = self.browsing.records().readings().iter();
        let book = books.find(|album| album.id == id);
        let known = book.and_then(|book| self.browsing.books().bookmark(book));
        let known = known.map(|it| it.place);
        // The listener went on elsewhere since: only the speed is new.
        if let Some(known) = known.clone().filter(|it| it.heard > bookmark.place.heard) {
            bookmark.place = known;
        }
        let is_new = known.as_ref() != Some(&bookmark.place);
        if let (Some(book), Some(threads)) = (book, &self.threads)
            && bookmark.place.is_finished
            && !self.browsing.books().is_finished(book)
        {
            let details = SessionDetails {
                finished: 1,
                ..SessionDetails::default()
            };
            let (item, zone) = (item_of_book(book), TimeZone::system());
            let spent = Spent::default();
            threads.journal.record(item, spent, &zone, details);
        }
        self.browsing.keep_book(id, bookmark);
        self.edition += 1;
        self.write_bookmarks();
        if is_new {
            self.tell_stop(id);
        }
    }

    /// Looks for where the listener stopped in the book that goes on, which another device
    /// may have read since.
    fn follow_book(&mut self) {
        let is_elsewhere = std::mem::take(&mut self.is_elsewhere);
        let listening = self.playing.listening();
        let read = listening.filter(|_| self.playing.is_playing());
        let read = read.map(|it| it.id().to_owned());
        if read == self.read {
            return;
        }
        if let Some(id) = &read {
            let books = self.browsing.records().readings();
            let book = books.iter().find(|book| book.id == *id);
            let place = book.and_then(|book| self.browsing.books().bookmark(book));
            let since = place.map(|it| it.place.heard);
            let account = scope_of(id).and_then(|owner| self.account(owner)).cloned();
            if account.is_some() && !is_elsewhere {
                self.playing.resume_book(since);
            } else {
                self.playing.follow_book(since);
            }
            if let (Some(account), Some(threads)) = (account, &self.threads) {
                threads.find_stops(&account, HASTE);
            }
        }
        self.read = read;
    }

    /// Tells the server of this book where the listener is in it now.
    fn tell_stop(&mut self, id: &str) {
        let account = scope_of(id).and_then(|owner| self.account(owner)).cloned();
        let books = self.browsing.records().readings();
        let stop = books.iter().find(|book| book.id == id);
        let stop = stop.and_then(|book| self.browsing.books().stop(book));
        if let (Some(account), Some(stop), Some(threads)) = (account, stop, &mut self.threads) {
            let keys = threads.downloads.keys().clone();
            if let Some(teller) = threads.teller(&account.owner()) {
                teller.stop_at(move || account.open(&keys), stop);
            }
        }
    }

    fn find_stops(&self, owner: &str) {
        if let (Some(account), Some(threads)) = (self.account(owner), &self.threads) {
            threads.find_stops(account, Duration::ZERO);
        }
    }

    /// The listener went on in some books, on another device.
    fn follow_stops(&mut self) {
        let moved = self.browsing.take_moved();
        if moved.is_empty() {
            return;
        }
        for id in &moved {
            let read = self.playing.listening().filter(|it| it.id() == id);
            let Some(read) = read else {
                continue;
            };
            if !self.playing.is_playing() {
                // The player would go on from the place before.
                self.playing.give_up(id);
                continue;
            }
            if !read.is_resuming() {
                continue;
            }
            let records = self.browsing.records();
            let Some(place) = records.readings().iter().position(|book| book.id == *id) else {
                continue;
            };
            let album = &records.readings()[place];
            let books = self.browsing.books();
            let (Some(book), Some(bookmark)) = (books.of(album), books.bookmark(album)) else {
                continue;
            };
            // They go on with a book that was finished elsewhere.
            if bookmark.place.is_finished {
                continue;
            }
            let (file, at) = book.resume(&bookmark.place);
            if read.book().is_same(book) {
                self.playing.read_from(file, at);
            } else {
                self.read_book(place, (file, at));
            }
            self.playing.follow_book(Some(bookmark.place.heard));
        }
        self.edition += 1;
        self.write_bookmarks();
    }

    fn write_bookmarks(&self) {
        if let Some(threads) = &self.threads {
            threads.keep(BOOKS, Some(self.browsing.books().bookmarks().clone()));
        }
    }

    /// Tells the servers that have these songs, and writes down the song that was left.
    fn tell(&mut self, heard: impl IntoIterator<Item = (Track, hearing::Heard)>) {
        if let (Some(listened), Some(threads)) = (self.hearing.take_listened(), &self.threads) {
            let song = listened.track.song();
            let (item, details) = match self.book_of(song) {
                // Its files are not songs: none is skipped, and it is finished once.
                Some(book) => (item_of_book(book), SessionDetails::default()),
                None => (item(song), listened.details),
            };
            let zone = TimeZone::system();
            threads.journal.record(item, listened.spent, &zone, details);
        }
        let tellers = self.threads.as_ref().map(|threads| &threads.tellers);
        for (track, heard) in heard {
            if let hearing::Heard::Enough(since) = heard
                && track.song().kind == Kind::Music
                && self.keeps_history()
                && bathynomos::allows_history()
            {
                self.browsing.count(track.song(), since);
                self.edition += 1;
                self.keep_plays();
            }
            let owner = scope_of(&track.song().id);
            if let Some(teller) = owner.and_then(|owner| tellers?.get(owner)) {
                teller.tell(&track, heard);
            }
        }
    }

    fn keep_plays(&self) {
        if let Some(threads) = &self.threads {
            threads.keep(PLAYS, Some(self.browsing.plays().clone()));
        }
    }

    /// The one that this file is of.
    fn book_of(&self, file: &Song) -> Option<&Album> {
        let records = self.browsing.records();
        records.readings().get(records.reading_of(&file.id)?)
    }

    fn remember(&mut self) {
        let song = self.playing.song();
        let Some(song) = song.filter(|it| it.song().kind == Kind::Music) else {
            return;
        };
        self.browsing.remember(song);
        self.edition += 1;
        if let Some(threads) = &self.threads {
            threads.keep(PLAYED, Some(self.browsing.played().to_vec()));
        }
    }

    fn answer(&mut self, button: Button, question: Question, is_on_it: bool) {
        match button {
            Button::Left if is_on_it => self.question = Some((question, false)),
            Button::Right if !is_on_it => self.question = Some((question, true)),
            Button::Confirm | Button::Back => {
                self.question = None;
                match question {
                    _ if button == Button::Back || !is_on_it => {}
                    Question::Quit => self.has_left = true,
                    Question::SignOut(place) => self.sign_out(place),
                    Question::Removal => {
                        let songs = self.to_remove.clone();
                        if let Some(threads) = &self.threads {
                            threads.downloads.remove(songs);
                        }
                        self.follow_downloads();
                    }
                    Question::Drives => self.ask_for_drives(),
                    Question::LeavePodcast => self.leave_podcast(),
                    Question::EraseHistory => self.erase_history(),
                }
            }
            _ => self.nudges.push(direction_of(button)),
        }
    }

    /// Does what may bring some music, as there is none.
    fn fill(&mut self) {
        if !self.is_ready || self.awaits_server {
            self.nudges.push(None);
        } else if let Some(place) = self.place_to_sign_in() {
            self.ask_for_server(place);
        } else {
            self.awaits_server = true;
            let accounts: Vec<_> = self.servers().iter().map(|it| it.account.clone()).collect();
            for account in accounts {
                self.read(account);
            }
        }
    }

    /// The application starts again once it is allowed to read them.
    fn ask_for_drives(&self) {
        if let Some(ask) = self.access.and_then(|access| access.ask) {
            ask();
        }
    }

    /// Whether nothing is over the home.
    fn is_home_seen(&self) -> bool {
        self.is_browsed() && self.browsing.is_home_seen()
    }

    /// Whether nothing is over what there is to play.
    fn is_browsed(&self) -> bool {
        !self.is_on_player && self.question.is_none() && self.linking.is_none()
    }

    /// The place of a server that asks the listener to sign in again, or the one after
    /// the last without any server.
    fn place_to_sign_in(&self) -> Option<usize> {
        let mut places = 0..self.servers().len();
        let is_refused = |place: &usize| self.is_refused(*place);
        places
            .find(is_refused)
            .or(self.servers().is_empty().then_some(0))
    }

    /// Has the settings show them.
    fn show_servers(&mut self) {
        let places = 0..self.servers().len();
        let servers = places.map(|place| self.is_refused(place)).collect();
        self.browsing.show_servers(servers);
    }

    /// Whether the server at this place does not let the listener in any more.
    fn is_refused(&self, place: usize) -> bool {
        let linked = self.servers().get(place);
        let trouble = linked.and_then(|it| self.trouble(&it.account.owner()));
        trouble == Some(Trouble::Refused)
    }

    /// Signs in again to the server at this place, or to another one without any there.
    fn ask_for_server(&mut self, place: usize) {
        let account = self.servers().get(place).map(|it| it.account.clone());
        let (address, name) = account.map_or_else(Default::default, |it| (it.address, it.name));
        self.linking = Some(Linking::new(self.arrangement(), address, name));
    }

    /// Where the letters of the keyboard are.
    fn arrangement(&self) -> Arrangement {
        let letters = self.letters.as_ref();
        letters.map_or(Arrangement::Qwerty, Letters::arrangement)
    }

    /// Whether some of what plays comes from the server of this owner.
    pub fn plays_from(&self, owner: &str) -> bool {
        let queue = self.playing.queue().songs();
        queue
            .iter()
            .any(|track| track.server().is_some() && scope_of(&track.song().id) == Some(owner))
    }

    fn stop_playing_from(&mut self, owner: &str) {
        if self.plays_from(owner) {
            self.playing.play(Queue::default());
            self.is_on_player = false;
            let heard = self.hearing.stop();
            self.tell(heard);
        }
    }

    /// Adds the music of this server, or reads it again when the listener is the same.
    fn link(&mut self, account: Account) {
        let owner = account.owner();
        // What it let in is of no use any more.
        let before = self.account(&owner).cloned();
        self.stop_playing_from(&owner);
        if let Some(servers) = &mut self.servers
            && let Err(error) = servers.link(account.clone(), None)
        {
            error!(%error, "the server has to be linked again");
        }
        self.troubles.remove(&owner);
        if let Some(threads) = &mut self.threads {
            account.adopt(threads.downloads.keys());
            if let Some(before) = before {
                threads.leave(before);
            }
        }
        self.awaits_server = true;
        self.read(account);
        self.follow_servers();
    }

    fn read(&mut self, account: Account) {
        if let Some(threads) = &mut self.threads {
            let teller = threads.teller(&account.owner());
            let listed = teller.map_or_else(Vec::new, |teller| teller.listed());
            threads.sources.read(ToRead { account, listed });
        }
    }

    fn sign_out(&mut self, place: usize) {
        let Some(linked) = self.servers().get(place) else {
            return;
        };
        let owner = linked.account.owner();
        self.forget_server(&owner);
        if let Some(servers) = &mut self.servers
            && let Err(error) = servers.unlink(&owner)
        {
            error!(%error, "a server that was left is still kept");
        }
        self.follow_servers();
    }

    /// Leaves nothing of the server of this owner here, and tells it.
    fn forget_server(&mut self, owner: &str) {
        self.stop_playing_from(owner);
        self.troubles.remove(owner);
        let account = self.account(owner).cloned();
        if let Some(threads) = &mut self.threads {
            threads.sources.leave(owner.to_owned());
            threads.downloads.forget(owner);
            if let Some(teller) = threads.teller(owner) {
                teller.forget();
            }
            if let Some(account) = account {
                threads.leave(account);
            }
        }
        if let Some(kept) = &self.kept_covers
            && let Err(error) = kept.remove(owner)
        {
            warn!(%error, "covers that nobody sees are left on this device");
        }
        self.browsing.forget_plays_of(owner);
        self.keep_plays();
        let count = self.list.len();
        self.list.retain(|song| scope_of(song) != Some(owner));
        if self.list.len() != count {
            self.keep_list();
        }
    }

    /// The servers are not the same any more.
    fn follow_servers(&mut self) {
        self.show_servers();
        if let Some(threads) = &self.threads {
            let accounts = self.servers().iter().map(|it| &it.account);
            threads.downloads.be(accounts);
        }
        self.follow_downloads();
    }

    /// Gives the threads what there is to do.
    fn obey(&mut self) {
        if self.has_closed_drive && self.is_home_seen() {
            self.has_closed_drive = false;
            self.question = Some((Question::Drives, false));
        }
        self.session.follow(&self.playing, Instant::now());
        if !self.playing.is_playing() {
            // The application may be ended while the song stands still.
            self.hearing.set_down();
            self.tell(None);
        }
        for errand in self.playing.take_errands() {
            if let Errand::Keep(id, kept) = errand {
                self.keep_book(&id, kept);
                continue;
            }
            let Some(threads) = &self.threads else {
                continue;
            };
            match errand {
                Errand::Play(order) => threads.play(order),
                Errand::FindWords(track) => threads.find_words(track),
                Errand::Keep(..) => {}
            }
        }
        self.follow_book();
    }
}

/// Whether someone typed where a podcast is, rather than its name. In doubt it is: an
/// address can hold a key, which is not for a directory to know.
fn is_address(words: &str) -> bool {
    let words = words.trim();
    words.contains("://")
        || (words.contains('?') && words.contains('='))
        || words.split_whitespace().any(|word| {
            word.split_once('.')
                .is_some_and(|(_, rest)| rest.contains('/'))
        })
        || (!words.contains(char::is_whitespace) && words.contains(['.', '/', '?', '@', ':']))
}

fn key(id: &str) -> String {
    Item::key(&[scope_of(id).unwrap_or_default(), id])
}

/// What the activity knows a song by.
fn item(song: &Song) -> Item {
    Item {
        kind: activity::Kind::Song,
        key: key(&song.id),
        title: song.title.clone(),
        details: ItemDetails {
            series: song.album.clone(),
            makers: song.artist.clone().into_iter().collect(),
            genres: song.genres.clone(),
            year: song.year.and_then(|year| year.try_into().ok()),
            length: Some(song.length.as_secs()).filter(|seconds| *seconds > 0),
            ..ItemDetails::default()
        },
    }
}

fn item_of_book(book: &Album) -> Item {
    let episode = book.songs.first().filter(|it| it.kind == Kind::Episode);
    if let Some(song) = episode {
        return Item {
            kind: activity::Kind::Podcast,
            key: key(&book.id),
            title: song.title.clone(),
            details: ItemDetails {
                series: song.album.clone(),
                makers: song.artist.clone().into_iter().collect(),
                length: Some(song.length.as_secs()).filter(|seconds| *seconds > 0),
                ..ItemDetails::default()
            },
        };
    }
    Item {
        kind: activity::Kind::Audiobook,
        key: key(&book.id),
        title: book.title.clone().unwrap_or_default(),
        details: ItemDetails {
            makers: book.artist.clone().into_iter().collect(),
            year: book.year.and_then(|year| year.try_into().ok()),
            length: Some(book.length.as_secs()).filter(|seconds| *seconds > 0),
            ..ItemDetails::default()
        },
    }
}

/// However the window closes.
impl Drop for Stage {
    fn drop(&mut self) {
        if let Some((id, bookmark)) = self.playing.bookmark() {
            self.keep_book(&id, bookmark);
        }
        let heard = self.hearing.stop();
        self.tell(heard);
    }
}

impl Threads {
    fn play(&self, order: Order<Track>) {
        if let Order::FollowWith(next) = &order {
            let track = next.as_ref().map(|(track, _)| track.clone());
            self.covers.prepare(track);
        }
        let done = self.player.obey(order.map(|track| track.location()));
        if let Err(error) = done {
            error!(%error, "the player does not obey");
        }
    }

    /// The one that tells the server of this owner.
    fn teller(&mut self, owner: &str) -> Option<&Teller> {
        if !self.tellers.contains_key(owner) {
            let teller = Teller::open(owed_in(&self.kept_in, owner));
            let teller = teller.inspect_err(|error| error!(%error, "a server is not told"));
            self.tellers.insert(owner.to_owned(), teller.ok()?);
        }
        self.tellers.get(owner)
    }

    /// Tells the server that this account is of no use any more.
    fn leave(&mut self, account: Account) {
        let keys = self.downloads.keys().clone();
        let owner = account.owner();
        let sign_out = account.sign_out(&keys);
        if let Some(teller) = self.teller(&owner) {
            teller.leave(sign_out);
        }
    }

    /// Looks for where the listener stopped in the books of a server, which may only come
    /// back meanwhile. What was asked before may still wait for another server.
    fn find_stops(&self, account: &Account, patience: Duration) {
        let tell = Arc::clone(&self.tell);
        // Its key keeps no file once the listener has left.
        let server = account.open(self.downloads.keys());
        let asking = thread::Builder::new().name("stops".to_owned());
        let asking = asking.spawn(move || {
            let since = Instant::now();
            loop {
                match server.stops() {
                    Ok(stops) => return tell(News::Stops(stops)),
                    Err(Error::Http(error)) if error.is_absence() && since.elapsed() < patience => {
                        thread::sleep(ASKED_EVERY);
                    }
                    Err(error) => {
                        warn!(%error, "a server does not tell where the listener stopped");
                        return;
                    }
                }
            }
        });
        if let Err(error) = asking {
            error!(%error, "a server is not asked where the listener stopped");
        }
    }

    /// Has the server answer, and tells what it says. What was asked before may
    /// still wait for another server.
    fn link(&self, ask: impl FnOnce() -> News + Send + 'static) {
        let tell = Arc::clone(&self.tell);
        let asking = thread::Builder::new().name("linking".to_owned());
        if let Err(error) = asking.spawn(move || tell(ask())) {
            error!(%error, "nothing is asked of the server");
        }
    }

    /// Writes one of the files that are kept, or removes it.
    fn keep(&self, name: &str, value: Option<impl Serialize + Send + 'static>) {
        let file = self.kept_in.join(name);
        self.keeper.run(move || {
            let kept = match value {
                Some(value) => files::keep(&file, &value),
                None => fs::remove_file(&file).or_else(|error| match error.kind() {
                    io::ErrorKind::NotFound => Ok(()),
                    _ => Err(error),
                }),
            };
            if let Err(error) = kept {
                warn!(%error, file = %file.display(), "a file is not kept");
            }
        });
    }

    fn read_book(&self, id: String, files: Vec<Track>) {
        let tell = Arc::clone(&self.tell);
        self.books.run(move || {
            let (book, is_whole) = marks::book_of(&files);
            tell(News::Book(id, book, is_whole));
        });
    }

    fn find_words(&self, track: Track) {
        let number = track.number();
        let tell = Arc::clone(&self.tell);
        let current = Arc::clone(&self.current);
        current.store(number, Ordering::Relaxed);
        self.reader.run(move || {
            if current.load(Ordering::Relaxed) != number {
                return;
            }
            let words = track.lyrics().unwrap_or_else(|error| {
                warn!(%error, "the words of a song are not read");
                None
            });
            tell(News::Words(track, words));
        });
    }
}

/// The file of what the server of this owner is still to be told.
fn owed_in(kept_in: &Path, owner: &str) -> PathBuf {
    kept_in.join(OWED).join(owner).with_extension("json")
}

/// What a file holds, if it can be read.
fn kept<T: DeserializeOwned>(file: &Path) -> Option<T> {
    files::read(file).unwrap_or_else(|error| {
        warn!(%error, file = %file.display(), "what was kept is not read");
        None
    })
}

#[cfg(test)]
mod tests {
    use bathynomos_audio_core::downloads::Copies;
    use bathynomos_audio_core::library::{Clue, InBook, Song};
    use bathynomos_audio_core::server::keys::Keyring;
    use bathynomos_audio_core::server::subsonic;
    use bathynomos_controller::Change;
    use bathynomos_controller::buttons::Device;
    use serde_json::json;

    use super::*;
    use crate::browsing::Setting;
    use crate::records::{Followed, Records, Shelf};
    use crate::track::Source;
    use crate::track::test::track;

    fn press(stage: &mut Stage, button: Button) {
        for change in [Change::Pressed(button), Change::Released(button)] {
            stage.hear(Heard::Button(Device::Keyboard, change));
        }
    }

    fn records(records: Records) -> News {
        News::Sources(Told::Records {
            records: Box::new(records),
            awaits_server: false,
        })
    }

    /// On the page of an album of two songs, the first of which plays.
    fn playing() -> Stage {
        let songs = ["a", "b"].map(|id| {
            track(Song {
                id: id.to_owned(),
                title: id.to_owned(),
                album: Some("Tides".to_owned()),
                ..Song::default()
            })
        });
        let clue = Clue::Song("a".to_owned());
        let mut stage = Stage::default();
        stage.learn(records(Records::new(songs.into(), &[clue])));
        press(&mut stage, Button::Confirm);
        assert!(!stage.is_on_player());
        press(&mut stage, Button::Confirm);
        stage.learn(News::Player(Report::Started(1)));
        stage
    }

    /// Reads a book of one file, half of which was heard, from its page.
    fn reading() -> Stage {
        let book = track(Song {
            id: "a".to_owned(),
            title: "a".to_owned(),
            kind: Kind::Book,
            album: Some("Tides".to_owned()),
            length: Duration::from_secs(1000),
            ..Song::default()
        });
        let mut stage = Stage::default();
        stage.learn(records(Records::new(vec![book], &[])));
        stage.listen(0, Start::Beginning);
        stage.learn(News::Player(Report::Started(1)));
        stage.learn(News::Player(Report::Reached(1, 500.0)));
        stage
    }

    fn heard(stage: &Stage) -> Option<Duration> {
        let album = stage.browsing.records().books().first()?;
        stage.browsing.books().heard(album)
    }

    /// They stopped there in the book on another device.
    fn stopped(at: u64, heard: Timestamp) -> News {
        News::Stops(vec![Stop {
            shelf: String::new(),
            at: Duration::from_secs(at),
            length: Duration::from_secs(1000),
            is_finished: false,
            heard,
        }])
    }

    #[test]
    fn a_podcast_is_looked_for_by_its_name_or_its_address() {
        for address in [
            "https://sea.example/feed",
            " sea.example/feed",
            "feed:sea.example",
            "nas:8080/feed?key=1",
            "sea.example/feed?key=1 2",
            "https://sea.example/private 2",
            "sea.example/private 2",
        ] {
            assert!(is_address(address), "{address}");
        }
        for name in ["Harbour", "The Dr. Deep Show", "99 % Sea"] {
            assert!(!is_address(name), "{name}");
        }
    }

    #[test]
    fn a_podcast_that_is_not_found_is_asked_for_again() {
        let mut stage = Stage::default();
        stage.linking = Some(Linking::of_podcast(Arrangement::Qwerty));
        for letter in "sea".chars() {
            stage.type_in(Input::Typed(letter));
        }
        stage.type_in(Input::Done);
        let is_waiting = |stage: &Stage| stage.linking().is_some_and(Linking::is_waiting);
        assert!(is_waiting(&stage));
        // Of an earlier question.
        stage.learn(News::Suggested(Number::MAX, Ok(Vec::new())));
        assert!(is_waiting(&stage));
        let number = (0..).find(|it| stage.linking().is_some_and(|linking| linking.awaits(*it)));
        stage.learn(News::Suggested(number.unwrap_or_default(), Ok(Vec::new())));
        let trouble = stage.linking().and_then(Linking::trouble);
        assert_eq!(trouble, Some(Trouble::NoServer));
    }

    #[test]
    fn a_book_that_stands_still_does_not_undo_what_was_heard_elsewhere() {
        let mut stage = reading();
        stage.playing.toggle();
        stage.obey();
        assert!(!stage.playing.is_playing());
        let known = stage.playing.bookmark();
        stage.learn(stopped(700, Timestamp::now() + Duration::from_secs(1)));
        assert_eq!(heard(&stage), Some(Duration::from_secs(700)));
        assert!(stage.playing.listening().is_none());
        // What the player still remembered would come too late.
        let faster = known.map(|(id, bookmark)| {
            let speed = 1.5;
            (id, Bookmark { speed, ..bookmark })
        });
        assert!(faster.is_some());
        if let Some((id, faster)) = faster {
            stage.keep_book(&id, faster);
        }
        assert_eq!(heard(&stage), Some(Duration::from_secs(700)));
        let album = &stage.browsing.records().books()[0];
        let speed = stage.browsing.books().bookmark(album).map(|it| it.speed);
        assert_eq!(speed, Some(1.5));
    }

    #[test]
    fn a_book_that_is_marked_as_heard_leaves_the_player() {
        let mut stage = reading();
        press(&mut stage, Button::Back);
        press(&mut stage, Button::Confirm);
        assert!(stage.browsing.leaf().is_some());
        // To the last action of the page.
        for _ in 0..3 {
            press(&mut stage, Button::Right);
        }
        press(&mut stage, Button::Confirm);
        assert!(stage.playing.listening().is_none());
        let album = stage.browsing.records().books().first().cloned();
        assert!(album.is_some_and(|it| stage.browsing.books().is_finished(&it)));
    }

    #[test]
    fn the_timer_goes_on_when_the_book_is_read_from_elsewhere() {
        let mut stage = reading();
        // The first value of the timer.
        for button in [Button::Down, Button::Right, Button::Right, Button::Confirm] {
            press(&mut stage, button);
        }
        for _ in 0..5 {
            press(&mut stage, Button::Up);
        }
        press(&mut stage, Button::Confirm);
        assert_eq!(heard(&stage), Some(Duration::from_secs(500)));
        stage.listen(0, Start::Beginning);
        stage.learn(News::Player(Report::Reached(1, 0.0)));
        assert_eq!(heard(&stage), None);
        let timer = stage.playing.listening().map(|it| it.timer().is_some());
        assert_eq!(timer, Some(true));
    }

    #[test]
    fn the_listener_goes_from_what_plays_to_the_album_and_back() {
        let mut stage = playing();
        assert!(stage.is_on_player());
        assert_eq!(stage.browsing.played(), ["a"]);
        press(&mut stage, Button::Back);
        assert!(!stage.is_on_player());
        assert!(stage.browsing.leaf().is_some());
        press(&mut stage, Button::Action);
        assert!(stage.is_on_player());
        assert_eq!(stage.take_nudges(), []);
        let mut stage = Stage::default();
        press(&mut stage, Button::Action);
        assert_eq!(stage.take_nudges(), [None]);
    }

    #[test]
    fn all_plays_once_there_is_something_to_play() {
        let mut stage = Stage::default();
        stage.play_all();
        stage.learn(records(Records::default()));
        assert!(!stage.is_on_player());
        let song = track(Song::default());
        // Those that were copied from the server, which is still to give the others.
        let mut early = records(Records::new(vec![song.clone()], &[]));
        if let News::Sources(Told::Records { awaits_server, .. }) = &mut early {
            *awaits_server = true;
        }
        stage.learn(early);
        assert!(!stage.is_on_player());
        stage.learn(records(Records::new(vec![song], &[])));
        assert!(stage.is_on_player());
    }

    #[test]
    fn the_listener_is_asked_before_they_leave() {
        let mut stage = playing();
        for _ in 0..4 {
            press(&mut stage, Button::Back);
        }
        assert_eq!(stage.question(), Some((Question::Quit, false)));
        press(&mut stage, Button::Confirm);
        assert_eq!((stage.question(), stage.has_left()), (None, false));
        press(&mut stage, Button::Back);
        press(&mut stage, Button::Right);
        press(&mut stage, Button::Back);
        assert_eq!((stage.question(), stage.has_left()), (None, false));
        for button in [Button::Back, Button::Right, Button::Confirm] {
            press(&mut stage, button);
        }
        assert!(stage.has_left());
    }

    #[test]
    fn a_server_is_linked_from_the_settings_or_when_there_is_no_music() {
        let mut stage = Stage::default();
        stage.learn(records(Records::default()));
        press(&mut stage, Button::Confirm);
        assert!(stage.linking().is_some());
        press(&mut stage, Button::Back);
        assert!(stage.linking().is_none());
        for button in [Button::Up, Button::Left, Button::Confirm, Button::Confirm] {
            press(&mut stage, button);
        }
        assert!(stage.linking().is_some());
        press(&mut stage, Button::Back);
        assert!(stage.browsing.is_on_settings());
    }

    fn account() -> serde_json::Result<Account> {
        let server = subsonic::Account::new("http://nas", "Ada", "secret");
        serde_json::from_value(json!({
            "server": "Navidrome", "name": "Ada", "address": "http://nas",
            "access": { "subsonic": server }
        }))
    }

    /// Of a listener who is signed in there.
    fn linked(accounts: impl IntoIterator<Item = Account>) -> anyhow::Result<Stage> {
        let directory = tempfile::tempdir()?;
        let mut servers = Servers::open(directory.path().join("servers.json"));
        for account in accounts {
            servers.link(account, None)?;
        }
        let mut stage = Stage::default();
        stage.servers = Some(servers);
        stage.show_servers();
        Ok(stage)
    }

    fn song_of(account: &Account) -> Track {
        let song = Song {
            id: format!("{}/a", account.owner()),
            ..Song::default()
        };
        Track::new(song, source_of(account))
    }

    fn source_of(account: &Account) -> Source {
        Source::Server(account.open(&Keyring::default()), Copies::default(), None)
    }

    /// The first files of a book of two files on a server.
    fn files_of(account: &Account, count: usize) -> News {
        let length = Duration::from_secs(1000);
        let files = ["a", "b"].into_iter().zip(0..).take(count);
        let files = files.map(|(id, place)| {
            let song = Song {
                id: format!("{}/{id}", account.owner()),
                title: id.to_owned(),
                kind: Kind::Book,
                album: Some("Tides".to_owned()),
                length,
                in_book: Some(InBook {
                    marks: Vec::new(),
                    start: length * place,
                    length: length * 2,
                }),
                ..Song::default()
            };
            Track::new(song, source_of(account))
        });
        records(Records::new(files.collect(), &[]))
    }

    const AGO: Duration = Duration::from_secs(60);

    /// Goes on with the first file of a book, where the listener was at 500 s two minutes
    /// ago.
    fn going_on(start: Start) -> anyhow::Result<(Stage, Account)> {
        let account = account()?;
        let mut stage = linked([account.clone()])?;
        stage.learn(files_of(&account, 1));
        stage.learn(stopped(500, Timestamp::now() - 2 * AGO));
        stage.listen(0, start);
        stage.obey();
        stage.learn(News::Player(Report::Started(1)));
        Ok((stage, account))
    }

    fn read_at(stage: &Stage) -> Option<(usize, u64)> {
        let (file, at) = stage.playing.listening()?.heard();
        Some((file, at.as_secs()))
    }

    #[test]
    fn a_book_that_has_just_gone_on_follows_a_server_that_answers_late() -> anyhow::Result<()> {
        let later = || stopped(700, Timestamp::now() - AGO);
        let (mut stage, _) = going_on(Start::Resume)?;
        stage.learn(News::Player(Report::Reached(1, 510.0)));
        assert_eq!(heard(&stage), Some(Duration::from_secs(510)));
        stage.learn(later());
        assert_eq!(read_at(&stage), Some((0, 695)));
        // From then on, it is the last place.
        assert_eq!(heard(&stage), Some(Duration::from_secs(695)));
        stage.learn(later());
        assert_eq!(read_at(&stage), Some((0, 695)));
        assert_eq!(heard(&stage), Some(Duration::from_secs(695)));

        let (mut stage, _) = going_on(Start::Resume)?;
        stage.learn(News::Player(Report::Reached(1, 510.0)));
        stage.toggle();
        stage.learn(later());
        assert!(stage.playing.listening().is_none());
        assert_eq!(heard(&stage), Some(Duration::from_secs(700)));

        let (mut stage, _) = going_on(Start::Beginning)?;
        stage.learn(News::Player(Report::Reached(1, 10.0)));
        stage.learn(later());
        assert_eq!(read_at(&stage), Some((0, 10)));
        assert_eq!(heard(&stage), Some(Duration::from_secs(10)));
        Ok(())
    }

    #[test]
    fn a_book_follows_the_listener_to_a_file_that_was_not_there() -> anyhow::Result<()> {
        let (mut stage, account) = going_on(Start::Resume)?;
        stage.learn(files_of(&account, 2));
        stage.learn(stopped(1200, Timestamp::now() - AGO));
        assert_eq!(read_at(&stage), Some((1, 195)));
        assert!(stage.playing.is_playing());
        assert_eq!(heard(&stage), Some(Duration::from_secs(1200)));
        Ok(())
    }

    #[test]
    fn a_book_that_was_finished_elsewhere_goes_on() -> anyhow::Result<()> {
        let (mut stage, _) = going_on(Start::Resume)?;
        let finished = Stop {
            shelf: String::new(),
            at: Duration::ZERO,
            length: Duration::from_secs(2000),
            is_finished: true,
            heard: Timestamp::now() - AGO,
        };
        stage.learn(News::Stops(vec![finished]));
        assert_eq!(read_at(&stage), Some((0, 495)));
        stage.learn(News::Player(Report::Reached(1, 510.0)));
        let album = stage.browsing.records().books()[0].clone();
        assert!(stage.browsing.books().is_finished(&album));
        Ok(())
    }

    #[test]
    fn what_a_server_plays_stops_when_the_listener_signs_out() -> anyhow::Result<()> {
        let account = account()?;
        let song = song_of(&account);
        let mut stage = linked([account])?;
        stage.learn(records(Records::default()));
        stage.play(Queue::new(vec![song], 0));
        stage.learn(News::Player(Report::Started(1)));
        for button in [
            Button::Back,
            Button::Up,
            Button::Left,
            Button::Confirm,
            Button::Confirm,
        ] {
            press(&mut stage, button);
        }
        assert_eq!(stage.question(), Some((Question::SignOut(0), false)));
        press(&mut stage, Button::Right);
        press(&mut stage, Button::Confirm);
        assert!(stage.servers().is_empty());
        assert!(stage.playing.song().is_none());
        // The server was told already.
        assert_eq!(stage.hearing.stop(), None);
        Ok(())
    }

    #[test]
    fn signing_in_again_starts_from_what_is_known() -> anyhow::Result<()> {
        let account = account()?;
        let owner = account.owner();
        let mut stage = linked([account])?;
        stage.learn(records(Records::default()));
        let refused = Told::Server(owner, Some(Trouble::Refused));
        stage.learn(News::Sources(refused));
        press(&mut stage, Button::Confirm);
        let address = stage.linking().map(|linking| linking.entry().given_back());
        assert_eq!(address.as_deref(), Some("http://nas"));
        Ok(())
    }

    #[test]
    fn erasing_goes_on_while_the_button_is_held() {
        let mut stage = Stage::default();
        let song = track(Song {
            album: Some("Moon".to_owned()),
            ..Song::default()
        });
        stage.learn(records(Records::new(vec![song], &[])));
        for button in [Button::Up, Button::Left, Button::Confirm] {
            press(&mut stage, button);
        }
        let held = Heard::Button(Device::Keyboard, Change::Pressed(Button::Confirm));
        // On a letter, then on the key that erases.
        stage.hear(held);
        assert!(!stage.is_ticking());
        press(&mut stage, Button::Confirm);
        press(&mut stage, Button::Up);
        press(&mut stage, Button::Right);
        stage.hear(held);
        assert!(stage.is_ticking());
    }

    #[test]
    fn a_finger_only_touches_what_is_seen() {
        let mut stage = playing();
        let control = Target::Playing(playing::Target::Control(playing::Control::Play));
        stage.touch(control, Button::Confirm);
        assert!(!stage.playing.is_playing());
        // The bar of the song is still there for a moment.
        stage.go_to_player();
        assert_eq!(stage.playing.face(), playing::Face::Cover);
        press(&mut stage, Button::Back);
        stage.touch(control, Button::Confirm);
        assert!(!stage.playing.is_playing());
        stage.ask_to_quit();
        assert!(stage.question().is_none());
        stage.go_to_player();
        assert!(stage.is_on_player());
    }

    fn drives(are_plugged: bool) -> News {
        News::Sources(Told::Drives { are_plugged })
    }

    fn closed_drives() -> Stage {
        let mut stage = Stage::default();
        stage.limit_drives(Access {
            is_given: false,
            ask: Some(|| {}),
        });
        stage
    }

    #[test]
    fn the_drives_are_asked_for_once_the_home_is_seen() {
        let mut stage = Stage::default();
        stage.learn(drives(true));
        assert_eq!((stage.question(), stage.may_read_drives()), (None, None));

        let mut stage = closed_drives();
        assert_eq!(stage.may_read_drives(), Some(false));
        stage.learn(drives(false));
        assert_eq!(stage.question(), None);
        stage.learn(drives(true));
        assert_eq!(stage.question(), Some((Question::Drives, false)));
        stage.learn(drives(false));
        assert_eq!(stage.question(), None);

        // Not over the settings.
        let mut stage = closed_drives();
        press(&mut stage, Button::Up);
        press(&mut stage, Button::Left);
        press(&mut stage, Button::Confirm);
        stage.learn(drives(true));
        assert_eq!(stage.question(), None);
        // The menu, then the home.
        press(&mut stage, Button::Back);
        press(&mut stage, Button::Back);
        assert_eq!(stage.question(), Some((Question::Drives, false)));
        // Only once.
        press(&mut stage, Button::Back);
        assert_eq!(stage.question(), None);
        stage.learn(News::Sources(Told::Server(String::new(), None)));
        assert_eq!(stage.question(), None);

        let mut stage = Stage::default();
        stage.limit_drives(Access {
            is_given: true,
            ask: Some(|| {}),
        });
        stage.learn(drives(true));
        assert_eq!(stage.question(), None);
    }

    #[test]
    fn the_gesture_of_the_system_leads_from_the_settings_to_the_home() {
        let mut stage = Stage::default();
        let settings = Target::Browsing(browsing::Target::Entry(browsing::Section::Settings));
        stage.touch(settings, Button::Confirm);
        assert!(stage.browsing.is_on_settings());
        assert!(stage.go_back());
        assert!(!stage.go_back());

        // The menu leads there too, without any music.
        stage.touch(settings, Button::Confirm);
        let home = Target::Browsing(browsing::Target::Entry(browsing::Section::Home));
        stage.touch(home, Button::Confirm);
        assert!(!stage.go_back());
    }

    #[test]
    fn the_gesture_of_the_system_goes_back_to_the_home_and_no_further() {
        let mut stage = playing();
        assert!(stage.go_back());
        assert!(!stage.is_on_player());
        assert!(stage.go_back());
        assert_eq!(stage.browsing.leaf(), None);
        assert!(!stage.go_back());
        assert_eq!(stage.question(), None);
        assert!(stage.playing.is_playing());
        stage.command(Command::Pause);
        assert!(!stage.playing.is_playing());
    }

    #[test]
    fn the_home_goes_on_with_its_first_album() {
        let mut stage = playing();
        stage.go_back();
        stage.go_back();
        stage.toggle();
        assert!(!stage.playing.is_playing());
        stage.resume();
        assert!(stage.is_on_player() && stage.playing.is_playing());

        // The bar goes to the next song from anywhere.
        stage.go_back();
        assert!(stage.playing.can_skip());
        stage.skip();
        let id = |stage: &Stage| stage.playing.song().map(|it| it.song().id.clone());
        assert_eq!(id(&stage).as_deref(), Some("b"));
        assert!(!stage.playing.can_skip() && !stage.is_on_player());
    }

    #[test]
    fn the_home_goes_on_with_its_first_book_once_nothing_covers_it() {
        let mut stage = reading();
        assert!(!stage.playing.can_skip());
        stage.touch(Target::Playing(playing::Target::List), Button::Confirm);
        assert!(stage.list.is_empty());
        stage.toggle();
        stage.resume();
        assert!(!stage.playing.is_playing());
        stage.go_back();
        let entry = |section| Target::Browsing(browsing::Target::Entry(section));
        stage.touch(entry(Section::Settings), Button::Confirm);
        stage.ask_to_quit();
        stage.resume();
        assert!(!stage.playing.is_playing());
        stage.touch(Target::Answer(0), Button::Confirm);
        stage.touch(entry(Section::Home), Button::Confirm);
        stage.resume();
        assert!(stage.is_on_player() && stage.playing.is_playing());
    }

    #[test]
    fn the_song_that_plays_goes_in_the_list_and_out() {
        let mut stage = playing();
        let drive = Shelf {
            tracks: stage.playing.queue().songs().to_vec(),
            ..Shelf::default()
        };
        let list = Target::Playing(playing::Target::List);
        for is_listed in [true, false] {
            stage.touch(list, Button::Confirm);
            stage.learn(records(Records::join(
                &drive,
                &[],
                &Followed::default(),
                &stage.list,
            )));
            assert_eq!(stage.is_song_listed(), is_listed);
        }
        // It is above the bar.
        press(&mut stage, Button::Down);
        assert_eq!(stage.playing.focus(), playing::Focus::Bar);
        press(&mut stage, Button::Up);
        assert_eq!(stage.playing.focus(), playing::Focus::List);
    }

    #[test]
    fn the_list_has_the_songs_that_no_server_has() -> anyhow::Result<()> {
        let song = |id: &str| Song {
            id: id.to_owned(),
            title: id.to_owned(),
            album: Some("Tides".to_owned()),
            album_artist: Some("Ada".to_owned()),
            track: Some(if id == "a" { 1 } else { 2 }),
            ..Song::default()
        };
        let account = account()?;
        let of_server = |title: &str| {
            let song = Song {
                id: format!("{}/{title}", account.owner()),
                ..song(title)
            };
            let source = Source::Server(account.open(&Keyring::default()), Copies::default(), None);
            Track::new(song, source)
        };
        let drive = Shelf {
            tracks: ["a", "b"].map(|id| track(song(id))).into(),
            ..Shelf::default()
        };
        let server = Shelf {
            tracks: vec![of_server("a")],
            ..Shelf::default()
        };
        let mut stage = linked([account.clone()])?;
        // The server is still to give its music.
        stage.learn(records(Records::join(
            &drive,
            &[],
            &Followed::default(),
            &[],
        )));
        for track in [&drive.tracks[0], &drive.tracks[1], &drive.tracks[0]] {
            stage.put_in_list(std::slice::from_ref(track), true);
        }
        assert_eq!(stage.list, ["b", "a"]);
        // It cannot be told of it.
        let refused = Trouble::Refused;
        stage.troubles.insert(account.owner(), refused);
        stage.learn(records(Records::join(
            &drive,
            &[&server],
            &Followed::default(),
            &stage.list,
        )));
        assert_eq!(stage.list, ["b", "a"]);
        stage.troubles.clear();
        stage.learn(records(Records::join(
            &drive,
            &[&server],
            &Followed::default(),
            &stage.list,
        )));
        assert_eq!(stage.list, ["b"]);
        stage.put_in_list(&drive.tracks, true);
        assert_eq!(stage.list, ["b"]);
        stage.put_in_list(&drive.tracks, false);
        assert!(stage.list.is_empty());
        Ok(())
    }

    #[test]
    fn a_question_is_answered_by_touch_before_all_else() {
        let mut stage = Stage::default();
        let settings = Target::Browsing(browsing::Target::Entry(browsing::Section::Settings));
        stage.touch(settings, Button::Confirm);
        assert!(stage.browsing.is_on_settings());
        stage.ask_to_quit();
        let server = Target::Browsing(browsing::Target::Setting(Setting::AnotherServer));
        stage.touch(server, Button::Confirm);
        assert!(matches!(stage.question(), Some((Question::Quit, _))));
        stage.touch(Target::Answer(0), Button::Confirm);
        assert!(stage.question().is_none());
        stage.touch(Target::Answer(0), Button::Confirm);
        assert!(stage.browsing.is_on_settings());
    }
}
