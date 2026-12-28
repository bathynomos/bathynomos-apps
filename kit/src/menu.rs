//! The menu over the pages of an application, by a controller: which page is open,
//! and which entry has the focus while the page does not.

use bathynomos_controller::buttons::Button;

/// What the menu leads to.
pub trait Entry: Clone + PartialEq {
    /// The page that an application starts on, and that the others go back to. It
    /// is always in the menu.
    const HOME: Self;

    /// Whether it stays over the pages in an upright window, where the others are
    /// under them.
    fn stays_on_top(&self) -> bool;
}

/// What a press on the menu asks for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Step<E> {
    Moved,
    /// To open this one, which may be open already.
    Choose(E),
    /// The home was opened in place of another page, and its entry has the focus.
    Home,
    /// To leave the application.
    Leave,
    /// Nothing is there.
    Nowhere,
}

#[derive(Debug)]
pub struct Menu<E> {
    /// From left to right.
    entries: Vec<E>,
    page: E,
    /// `None` while the page has the focus.
    focus: Option<E>,
    pub is_upright: bool,
}

impl<E: Entry> Default for Menu<E> {
    fn default() -> Self {
        Self::new(vec![E::HOME])
    }
}

impl<E: Entry> Menu<E> {
    pub fn new(entries: Vec<E>) -> Self {
        Self {
            entries,
            page: E::HOME,
            focus: None,
            is_upright: false,
        }
    }

    pub fn entries(&self) -> &[E] {
        &self.entries
    }

    /// The one that is open. It stays open once it has no entry any more.
    pub fn page(&self) -> &E {
        &self.page
    }

    pub fn has(&self, entry: &E) -> bool {
        self.entries.contains(entry)
    }

    /// The entry that has the focus. A page that `is_empty` leaves it to its own.
    pub fn focus(&self, is_empty: bool) -> Option<E> {
        let own = || is_empty.then(|| self.entry_of_page());
        self.focus.clone().or_else(own)
    }

    /// The menu has other entries now.
    pub fn renew(&mut self, entries: Vec<E>) {
        self.entries = entries;
        if self.focus.as_ref().is_some_and(|it| !self.has(it)) {
            self.focus = Some(self.entry_of_page());
        }
    }

    /// Shows the home in place of a page that has no entry any more. The focus stays
    /// in the menu if it is there.
    pub fn leave_page_that_is_gone(&mut self) {
        if !self.has(&self.page) {
            self.page = E::HOME;
        }
    }

    /// Opens a page, which has the focus.
    pub fn open(&mut self, page: E) {
        (self.page, self.focus) = (page, None);
    }

    /// Gives the focus to an entry. False when it is not there.
    pub fn point(&mut self, entry: E) -> bool {
        let is_there = self.has(&entry);
        if is_there {
            self.focus = Some(entry);
        }
        is_there
    }

    /// Gives the focus to the page that is open.
    pub fn enter(&mut self) {
        self.focus = None;
    }

    /// A press while an entry has the focus.
    pub fn press(&mut self, button: Button, is_empty: bool) -> Step<E> {
        let Some(entry) = self.focus(is_empty) else {
            return Step::Nowhere;
        };
        let is_under = self.is_under(&entry);
        match button {
            Button::Left | Button::Right => {
                let line = |it: &&E| self.is_under(it) == is_under;
                let mut line: Vec<&E> = self.entries.iter().filter(line).collect();
                if button == Button::Left {
                    line.reverse();
                }
                let next = line.into_iter().skip_while(|it| **it != entry).nth(1);
                match next.cloned() {
                    Some(next) => {
                        self.focus = Some(next);
                        Step::Moved
                    }
                    None => Step::Nowhere,
                }
            }
            Button::Up if !is_under => Step::Nowhere,
            Button::Down if is_under => Step::Nowhere,
            Button::Up | Button::Down if !is_empty => {
                self.enter();
                Step::Moved
            }
            // The other side of the page is the next thing there.
            Button::Up | Button::Down if self.is_upright && self.leave_page(button) => Step::Moved,
            Button::Confirm => Step::Choose(entry),
            Button::Back if self.page == E::HOME => Step::Leave,
            Button::Back => {
                (self.page, self.focus) = (E::HOME, Some(E::HOME));
                Step::Home
            }
            _ => Step::Nowhere,
        }
    }

    /// Goes from the page to what a press past its first or last line, or to go
    /// back, leads to. False when nothing is there.
    pub fn leave_page(&mut self, button: Button) -> bool {
        let is_under = self.is_under(&self.page);
        let own = Some(self.entry_of_page());
        let mut on_top = self.entries.iter().filter(|it| it.stays_on_top());
        let entry = match button {
            Button::Back => own,
            Button::Up if is_under => on_top.next_back().cloned(),
            Button::Up => own,
            Button::Down if is_under => own,
            Button::Down if self.is_upright => Some(E::HOME),
            _ => None,
        };
        let is_there = entry.is_some();
        if is_there {
            self.focus = entry;
        }
        is_there
    }

    fn is_under(&self, entry: &E) -> bool {
        self.is_upright && !entry.stays_on_top()
    }

    /// That of the home, once the page has none any more.
    fn entry_of_page(&self) -> E {
        let entry = Some(&self.page).filter(|page| self.has(page));
        entry.cloned().unwrap_or(E::HOME)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    enum Page {
        Settings,
        Search,
        Home,
        Films,
        Kept,
    }

    impl Entry for Page {
        const HOME: Self = Self::Home;

        fn stays_on_top(&self) -> bool {
            matches!(self, Self::Settings | Self::Search)
        }
    }

    fn menu(is_upright: bool) -> Menu<Page> {
        use Page::{Films, Home, Kept, Search, Settings};
        let mut menu = Menu::new(vec![Settings, Search, Home, Films, Kept]);
        menu.is_upright = is_upright;
        menu
    }

    #[test]
    fn all_the_entries_are_on_one_line_over_a_wide_page() {
        let mut menu = menu(false);
        assert_eq!(menu.focus(false), None);
        assert!(!menu.leave_page(Button::Down));
        assert!(menu.leave_page(Button::Up));
        assert_eq!(menu.focus(false), Some(Page::Home));
        assert_eq!(menu.press(Button::Up, false), Step::Nowhere);
        for page in [Page::Search, Page::Settings] {
            assert_eq!(menu.press(Button::Left, false), Step::Moved);
            assert_eq!(menu.focus(false), Some(page));
        }
        assert_eq!(menu.press(Button::Left, false), Step::Nowhere);
        assert_eq!(menu.press(Button::Down, false), Step::Moved);
        assert_eq!((menu.focus(false), menu.page()), (None, &Page::Home));
    }

    #[test]
    fn the_pages_are_under_an_upright_one() {
        let mut menu = menu(true);
        assert!(menu.leave_page(Button::Down));
        assert_eq!(menu.focus(false), Some(Page::Home));
        assert_eq!(menu.press(Button::Left, false), Step::Nowhere);
        assert_eq!(menu.press(Button::Right, false), Step::Moved);
        assert_eq!(menu.press(Button::Down, false), Step::Nowhere);
        assert_eq!(menu.press(Button::Up, false), Step::Moved);
        assert!(menu.leave_page(Button::Up));
        assert_eq!(menu.focus(false), Some(Page::Search));
        assert_eq!(menu.press(Button::Right, false), Step::Nowhere);
        menu.open(Page::Settings);
        assert!(menu.leave_page(Button::Up));
        assert_eq!(menu.focus(false), Some(Page::Settings));
        assert_eq!(menu.press(Button::Down, false), Step::Moved);
        assert!(menu.leave_page(Button::Down));
        assert_eq!(menu.focus(false), Some(Page::Home));
    }

    #[test]
    fn an_empty_page_leaves_the_focus_to_the_menu() {
        let mut wide = menu(false);
        wide.open(Page::Films);
        assert_eq!(wide.focus(true), Some(Page::Films));
        assert_eq!(wide.press(Button::Down, true), Step::Nowhere);
        assert_eq!(wide.focus(false), None, "it was only waiting there");
        assert_eq!(wide.press(Button::Right, true), Step::Moved);
        assert_eq!(wide.focus(false), Some(Page::Kept));

        let mut upright = menu(true);
        for (button, entry) in [
            (Button::Up, Page::Search),
            (Button::Down, Page::Home),
            (Button::Up, Page::Search),
        ] {
            assert_eq!(upright.press(button, true), Step::Moved);
            assert_eq!(upright.focus(true), Some(entry));
        }
    }

    #[test]
    fn going_back_leads_to_the_home_then_out() {
        let mut menu = menu(false);
        menu.open(Page::Kept);
        assert!(menu.leave_page(Button::Back));
        assert_eq!(menu.press(Button::Left, false), Step::Moved);
        assert_eq!(
            menu.press(Button::Confirm, false),
            Step::Choose(Page::Films)
        );
        assert_eq!(menu.press(Button::Back, false), Step::Home);
        assert_eq!(
            (menu.page(), menu.focus(false)),
            (&Page::Home, Some(Page::Home))
        );
        assert_eq!(menu.press(Button::Back, false), Step::Leave);
    }

    #[test]
    fn the_focus_does_not_stay_on_an_entry_that_is_gone() {
        let mut menu = menu(false);
        menu.open(Page::Films);
        assert!(menu.point(Page::Kept));
        menu.renew(vec![Page::Settings, Page::Home, Page::Films]);
        assert_eq!(menu.focus(false), Some(Page::Films));
        assert!(!menu.point(Page::Kept));
        menu.renew(vec![Page::Settings, Page::Home]);
        assert_eq!(
            (menu.page(), menu.focus(false)),
            (&Page::Films, Some(Page::Home))
        );
        menu.leave_page_that_is_gone();
        assert_eq!(
            (menu.page(), menu.focus(false)),
            (&Page::Home, Some(Page::Home))
        );
        menu.enter();
        assert_eq!(menu.focus(false), None);
    }
}
