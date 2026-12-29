//! What the page of the updates shows, and what its buttons do.

use std::time::{Duration, SystemTime};

use bathynomos_controller::buttons::Button;
use bathynomos_kit::releases::{Release, Version};
use serde::{Deserialize, Serialize};

/// How long after a look the next one comes, and after one that found nobody.
const EVERY: Duration = Duration::from_secs(24 * 60 * 60);
const AGAIN: Duration = Duration::from_secs(15 * 60);

/// What lasts from one run to the next.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Choice {
    /// Whether the application looks by itself.
    pub looks: bool,
    /// The last version that the user was told of.
    told: Option<String>,
}

impl Default for Choice {
    fn default() -> Self {
        Self {
            looks: true,
            told: None,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Stage {
    #[default]
    UpToDate,
    Looking,
    NotFound,
    Available,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Focus {
    /// What has the application look by itself.
    Switch,
    /// The button that closes the page.
    #[default]
    Leaving,
    /// The one that goes on, when there is one.
    Acting,
}

/// What is to be done out of the page.
#[derive(Debug, PartialEq, Eq)]
pub enum Order {
    /// Writes [`Page::choice`].
    Keep,
    Look,
    /// Has the browser download the file of the release.
    Download(Release),
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct News {
    pub of_this: Vec<String>,
    pub of_newer: Vec<String>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Rest {
    pub above: bool,
    pub below: bool,
}

#[derive(Debug, Default)]
pub struct Page {
    pub choice: Choice,
    /// The version that runs.
    version: Option<Version>,
    is_open: bool,
    stage: Stage,
    focus: Focus,
    newer: Option<Release>,
    /// What is new in the version that runs, and since then.
    news: News,
    /// Whether the rest of the news is above or below what is shown of them.
    rest: Rest,
    /// How many times the user went on in the news, less those they went back.
    steps: i32,
    /// Whether a browser can download the file of the newer version.
    has_browser: bool,
    /// When the last look ended, and how long it holds.
    last_look: Option<(SystemTime, Duration)>,
}

impl Page {
    pub fn new(
        choice: Choice,
        version: Option<Version>,
        news: Vec<String>,
        has_browser: bool,
    ) -> Self {
        Self {
            choice,
            version,
            news: News {
                of_this: news,
                of_newer: Vec::new(),
            },
            has_browser,
            ..Self::default()
        }
    }

    pub fn is_open(&self) -> bool {
        self.is_open
    }

    pub fn stage(&self) -> Stage {
        self.stage
    }

    pub fn newer(&self) -> Option<&Release> {
        self.newer.as_ref()
    }

    /// What is new in the version that the page tells of.
    pub fn news(&self) -> &[String] {
        match self.stage {
            Stage::UpToDate | Stage::NotFound => &self.news.of_this,
            Stage::Available => &self.news.of_newer,
            Stage::Looking => &[],
        }
    }

    pub fn steps(&self) -> i32 {
        self.steps
    }

    /// Where the view is in the news.
    pub fn place(&mut self, rest: Rest) {
        self.rest = rest;
    }

    pub fn focus(&self) -> Focus {
        if self.focus == Focus::Acting && !self.acts() {
            Focus::Leaving
        } else {
            self.focus
        }
    }

    /// Whether a button goes on from here.
    fn acts(&self) -> bool {
        match self.stage {
            Stage::UpToDate | Stage::Looking => false,
            Stage::NotFound => true,
            Stage::Available => self.has_browser,
        }
    }

    pub fn has_browser(&self) -> bool {
        self.has_browser
    }

    /// No browser took the file: the page tells where it is instead.
    pub fn miss_browser(&mut self) {
        self.has_browser = false;
    }

    /// Whether the user is to be told of the newer version.
    pub fn has_news(&self) -> bool {
        self.choice.looks
            && !self.is_open
            && self.stage == Stage::Available
            && self.newer_name() != self.choice.told
    }

    fn newer_name(&self) -> Option<String> {
        Some(self.newer.as_ref()?.version.to_string())
    }

    /// The user knows of the newer version.
    pub fn tell(&mut self) -> Option<Order> {
        let newer = self.newer_name()?;
        if self.choice.told.as_ref() == Some(&newer) {
            return None;
        }
        self.choice.told = Some(newer);
        Some(Order::Keep)
    }

    pub fn look_if_due(&mut self, now: SystemTime) -> Option<Order> {
        (self.choice.looks && self.is_due(now)).then(|| self.look())
    }

    /// Whether the last look is too old, or from a clock that was set back since.
    fn is_due(&self, now: SystemTime) -> bool {
        let is_old = self.last_look.is_none_or(|(end, holds)| {
            now.duration_since(end)
                .map_or(true, |elapsed| elapsed >= holds)
        });
        is_old && self.stage != Stage::Looking
    }

    fn look(&mut self) -> Order {
        self.stage = Stage::Looking;
        Order::Look
    }

    /// The newest release, if the look had an answer.
    pub fn learn(
        &mut self,
        found: Option<Option<(Release, Vec<String>)>>,
        now: SystemTime,
    ) -> Option<Order> {
        let is_answered = found.is_some();
        self.last_look = Some((now, if is_answered { EVERY } else { AGAIN }));
        if let Some(newest) = found {
            let newer = newest.filter(|(it, _)| Some(it.version) > self.version);
            let (newer, news) = newer.unzip();
            let news = news.unwrap_or_default();
            // The release may answer without its news, which are known already.
            if newer != self.newer || !news.is_empty() {
                self.news.of_newer = news;
            }
            self.newer = newer;
        }
        self.stage = match (&self.newer, is_answered) {
            (Some(_), _) => Stage::Available,
            (None, true) => Stage::UpToDate,
            (None, false) => Stage::NotFound,
        };
        if self.is_open { self.tell() } else { None }
    }

    pub fn open(&mut self, now: SystemTime) -> Option<Order> {
        self.is_open = true;
        self.focus = Focus::Leaving;
        match self.stage {
            Stage::UpToDate | Stage::NotFound => Some(self.look()),
            _ if self.is_due(now) => Some(self.look()),
            _ => self.tell(),
        }
    }

    pub fn press(&mut self, button: Button) -> Option<Order> {
        match (button, self.focus()) {
            (Button::Down, focus) if focus != Focus::Switch && self.rest.below => self.steps += 1,
            (Button::Up, focus) if focus != Focus::Switch && self.rest.above => self.steps -= 1,
            (Button::Down, _) => self.focus = Focus::Switch,
            (Button::Up, Focus::Switch) | (Button::Left, Focus::Acting) => {
                self.focus = Focus::Leaving;
            }
            (Button::Right, Focus::Leaving) => self.focus = Focus::Acting,
            (Button::Confirm, focus) => return self.choose(focus),
            (Button::Back, _) => self.is_open = false,
            _ => {}
        }
        None
    }

    pub fn choose(&mut self, part: Focus) -> Option<Order> {
        self.focus = part;
        match self.focus() {
            Focus::Switch => {
                self.choice.looks = !self.choice.looks;
                Some(Order::Keep)
            }
            Focus::Leaving => {
                self.is_open = false;
                None
            }
            Focus::Acting => self.go_on(),
        }
    }

    fn go_on(&mut self) -> Option<Order> {
        match self.stage {
            Stage::NotFound => Some(self.look()),
            Stage::Available => self.newer.clone().map(Order::Download),
            Stage::UpToDate | Stage::Looking => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use bathynomos_kit::releases::Release;

    use super::*;

    type TestResult = Result<(), Box<dyn std::error::Error>>;

    fn page() -> Result<Page, Box<dyn std::error::Error>> {
        Ok(Page::new(
            Choice::default(),
            Some("0.1.2".parse()?),
            vec!["This.".to_owned()],
            true,
        ))
    }

    type Found = Option<(Release, Vec<String>)>;

    fn release(version: &str) -> Result<Found, Box<dyn std::error::Error>> {
        let release = Release::new(version.parse()?, String::new(), 1);
        Ok(Some((release, vec!["That.".to_owned()])))
    }

    /// The page of a newer version, open.
    fn offered() -> Result<Page, Box<dyn std::error::Error>> {
        let mut page = page()?;
        page.open(SystemTime::now());
        page.learn(Some(release("0.1.3")?), SystemTime::now());
        Ok(page)
    }

    #[test]
    fn it_looks_at_the_start_then_every_day() -> TestResult {
        let mut page = page()?;
        let start = SystemTime::now();
        assert_eq!(page.look_if_due(start), Some(Order::Look));
        assert_eq!(page.look_if_due(start), None, "it is looking");
        page.learn(None, start);
        assert_eq!(page.look_if_due(start + AGAIN / 2), None);
        assert_eq!(page.look_if_due(start + AGAIN), Some(Order::Look));
        page.learn(Some(release("0.1.2")?), start);
        assert_eq!(page.stage(), Stage::UpToDate);
        assert!(!page.has_news());
        assert_eq!(page.look_if_due(start + AGAIN), None);
        assert_eq!(page.look_if_due(start + EVERY), Some(Order::Look));
        Ok(())
    }

    #[test]
    fn the_switch_only_stops_what_nobody_asked_for() -> TestResult {
        let mut page = page()?;
        page.open(SystemTime::now());
        page.learn(Some(None), SystemTime::now());
        assert_eq!(page.press(Button::Down), None);
        assert_eq!(page.press(Button::Confirm), Some(Order::Keep));
        assert_eq!(page.look_if_due(SystemTime::now() + 2 * EVERY), None);
        page.press(Button::Back);
        assert!(!page.is_open());
        assert_eq!(page.open(SystemTime::now()), Some(Order::Look));
        Ok(())
    }

    #[test]
    fn a_version_is_told_once() -> TestResult {
        let mut page = page()?;
        page.learn(Some(release("0.1.3")?), SystemTime::now());
        assert!(page.has_news());
        assert_eq!(page.tell(), Some(Order::Keep));
        assert!(!page.has_news());
        let mut again = Page::new(page.choice.clone(), page.version, Vec::new(), true);
        again.learn(Some(release("0.1.3")?), SystemTime::now());
        assert!(!again.has_news());
        again.learn(Some(release("0.1.4")?), SystemTime::now());
        assert!(again.has_news());
        again.open(SystemTime::now());
        assert!(!again.has_news());
        Ok(())
    }

    #[test]
    fn an_older_release_is_no_update() -> TestResult {
        let mut page = page()?;
        page.learn(Some(release("0.1.1")?), SystemTime::now());
        assert_eq!((page.stage(), page.newer()), (Stage::UpToDate, None));
        Ok(())
    }

    #[test]
    fn the_browser_downloads_the_newer_version() -> TestResult {
        let mut page = offered()?;
        page.press(Button::Right);
        let order = page.press(Button::Confirm);
        assert_eq!(order, page.newer().cloned().map(Order::Download));
        assert!(page.is_open(), "for whoever comes back without it");
        assert_eq!(page.stage(), Stage::Available);
        Ok(())
    }

    #[test]
    fn without_a_browser_nothing_is_offered() -> TestResult {
        let mut page = offered()?;
        page.press(Button::Right);
        page.miss_browser();
        assert_eq!(page.focus(), Focus::Leaving);
        page.press(Button::Right);
        page.press(Button::Confirm);
        assert!(!page.is_open());
        Ok(())
    }

    #[test]
    fn a_clock_that_goes_back_does_not_put_the_look_off() -> TestResult {
        let mut page = page()?;
        let now = SystemTime::now();
        page.learn(Some(None), now + 100 * EVERY);
        assert_eq!(page.look_if_due(now), Some(Order::Look));
        Ok(())
    }

    #[test]
    fn the_focus_leaves_a_button_that_goes() -> TestResult {
        let mut page = page()?;
        page.open(SystemTime::now());
        page.learn(None, SystemTime::now());
        page.press(Button::Right);
        assert_eq!(page.focus(), Focus::Acting);
        assert_eq!(page.press(Button::Confirm), Some(Order::Look));
        assert_eq!(page.focus(), Focus::Leaving);
        page.press(Button::Confirm);
        assert!(!page.is_open());
        Ok(())
    }

    #[test]
    fn the_page_tells_what_is_new_in_the_version_it_is_about() -> TestResult {
        let mut page = page()?;
        assert_eq!(page.news(), ["This."]);
        page.open(SystemTime::now());
        assert!(page.news().is_empty(), "while it looks");
        page.learn(None, SystemTime::now());
        assert_eq!(page.news(), ["This."], "without a network");
        page.learn(Some(release("0.1.3")?), SystemTime::now());
        assert_eq!(page.news(), ["That."]);
        let newer = page.newer().cloned().ok_or("no newer version")?;
        page.learn(Some(Some((newer, Vec::new()))), SystemTime::now());
        assert_eq!(page.news(), ["That."], "although they did not come again");
        page.learn(Some(release("0.1.2")?), SystemTime::now());
        assert_eq!(page.news(), ["This."]);
        Ok(())
    }

    #[test]
    fn long_news_are_read_to_their_end_before_the_focus_goes_down() -> TestResult {
        let mut page = offered()?;
        page.place(Rest {
            above: false,
            below: true,
        });
        page.press(Button::Down);
        assert_eq!((page.steps(), page.focus()), (1, Focus::Leaving));
        page.place(Rest {
            above: true,
            below: false,
        });
        page.press(Button::Down);
        assert_eq!((page.steps(), page.focus()), (1, Focus::Switch));
        page.press(Button::Up);
        assert_eq!((page.steps(), page.focus()), (1, Focus::Leaving));
        page.press(Button::Up);
        assert_eq!((page.steps(), page.focus()), (0, Focus::Leaving));
        Ok(())
    }
}
