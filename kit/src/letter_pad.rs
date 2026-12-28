//! The letters that a search is typed with, close to each other: what is found
//! stays in sight beside them.

use bathynomos_controller::buttons::Button;

/// How many letters are side by side.
pub const COLUMNS: usize = 6;
/// The keys above the letters, which share the same width.
const WIDE: [Key; 2] = [Key::Space, Key::Erase];
const LETTERS: &str = "abcdefghijklmnopqrstuvwxyz1234567890";
/// Longer than what helps to find something, in letters.
pub const LONGEST: usize = 30;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    Space,
    Erase,
    Letter(char),
}

#[derive(Debug)]
pub struct LetterPad {
    text: String,
    /// The one that has the focus, in [`Self::keys`].
    key: usize,
}

impl Default for LetterPad {
    fn default() -> Self {
        Self {
            text: String::new(),
            // The first letter.
            key: WIDE.len(),
        }
    }
}

impl LetterPad {
    /// From the first to the last: the two wide keys, then the letters.
    pub fn keys() -> impl Iterator<Item = Key> {
        WIDE.into_iter().chain(LETTERS.chars().map(Key::Letter))
    }

    /// The column and the line where a key starts, and how many columns it covers.
    pub fn place(key: usize) -> (usize, usize, usize) {
        match key.checked_sub(WIDE.len()) {
            Some(letter) => (letter % COLUMNS, 1 + letter / COLUMNS, 1),
            None => {
                let span = COLUMNS / WIDE.len();
                (key * span, 0, span)
            }
        }
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    /// The keyboard of the system gives the whole text.
    pub fn type_all(&mut self, text: &str) {
        self.text = text.chars().take(LONGEST).collect();
    }

    /// Puts a name in place of what was typed, however long.
    pub fn fill(&mut self, text: &str) {
        text.clone_into(&mut self.text);
    }

    /// The one that has the focus.
    pub fn key(&self) -> usize {
        self.key
    }

    /// Gives the focus to this key, if there is one.
    pub fn point(&mut self, key: usize) -> bool {
        let is_there = key < Self::keys().count();
        if is_there {
            self.key = key;
        }
        is_there
    }

    pub fn is_on_first_line(&self) -> bool {
        self.key < WIDE.len()
    }

    pub fn go_to_first_line(&mut self) {
        if !self.is_on_first_line() {
            self.key = 0;
        }
    }

    pub fn go_to_last_line(&mut self) {
        self.key = Self::keys().count() - COLUMNS;
    }

    /// Whether the key that has the focus acts again while it is held.
    pub fn repeats(&self) -> bool {
        Self::keys().nth(self.key) == Some(Key::Erase)
    }

    /// Types with the key that has the focus.
    pub fn press(&mut self) {
        match Self::keys().nth(self.key) {
            Some(Key::Erase) => self.erase(),
            Some(Key::Letter(letter)) => self.push(letter),
            Some(Key::Space) => self.push(' '),
            None => {}
        }
    }

    /// Types with a real keyboard.
    pub fn type_text(&mut self, typed: &str) {
        for letter in typed.chars().filter(|it| !it.is_control()) {
            self.push(letter);
        }
    }

    pub fn erase(&mut self) {
        self.text.pop();
    }

    /// One space is between two words, and none before the first.
    fn push(&mut self, letter: char) {
        let is_space_too_many = self.text.is_empty() || self.text.ends_with(' ');
        if self.text.chars().count() < LONGEST && !(letter == ' ' && is_space_too_many) {
            self.text.push(letter);
        }
    }

    /// False when there is no key in this direction.
    pub fn move_focus(&mut self, button: Button) -> bool {
        let count = Self::keys().count();
        let key = match self.key.checked_sub(WIDE.len()) {
            None => match button {
                Button::Left => self.key.checked_sub(1),
                Button::Right => Some(self.key + 1).filter(|key| *key < WIDE.len()),
                Button::Down => Some(WIDE.len() + self.key * COLUMNS / WIDE.len()),
                _ => None,
            },
            Some(letter) => {
                let column = letter % COLUMNS;
                match button {
                    Button::Left if column > 0 => Some(self.key - 1),
                    Button::Right if column + 1 < COLUMNS => Some(self.key + 1),
                    Button::Up if letter < COLUMNS => Some(column * WIDE.len() / COLUMNS),
                    Button::Up => Some(self.key - COLUMNS),
                    Button::Down => Some(self.key + COLUMNS).filter(|key| *key < count),
                    _ => None,
                }
            }
        };
        self.key = key.unwrap_or(self.key);
        key.is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Goes to a key and presses it.
    fn press(pad: &mut LetterPad, key: Key) {
        let place = LetterPad::keys().position(|it| it == key);
        assert!(place.is_some_and(|place| pad.point(place)));
        pad.press();
    }

    #[test]
    fn a_text_has_one_space_between_two_words_and_can_be_erased() {
        let mut pad = LetterPad::default();
        for letter in " la  d".chars() {
            let key = match letter {
                ' ' => Key::Space,
                letter => Key::Letter(letter),
            };
            press(&mut pad, key);
        }
        assert_eq!(pad.text(), "la d");
        assert!(!pad.repeats());
        for _ in 0..9 {
            press(&mut pad, Key::Erase);
            assert!(pad.repeats());
        }
        assert_eq!(pad.text(), "");
    }

    #[test]
    fn a_real_keyboard_types_what_it_prints() {
        let mut pad = LetterPad::default();
        for typed in [" ", "É", " ", " ", "\r", "\u{8}", "!"] {
            pad.type_text(typed);
        }
        assert_eq!(pad.text(), "É !");
    }

    #[test]
    fn the_focus_stops_at_the_edges() {
        let mut pad = LetterPad::default();
        assert!(!pad.move_focus(Button::Left));
        assert!(pad.move_focus(Button::Up));
        assert!(pad.is_on_first_line());
        assert!(!pad.move_focus(Button::Up));
        assert!(pad.move_focus(Button::Right));
        assert!(!pad.move_focus(Button::Right));
        assert!(pad.move_focus(Button::Down));
        // Under the middle of the wide key.
        assert_eq!(pad.key(), WIDE.len() + COLUMNS / 2);
        while pad.move_focus(Button::Down) {}
        let last = pad.key();
        pad.go_to_last_line();
        assert_eq!(pad.key(), last - COLUMNS / 2);
        assert!(!pad.point(LetterPad::keys().count()));
    }
}
