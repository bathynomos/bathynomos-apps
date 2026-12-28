//! What can be done with what has the focus, beside opening it: a list that opens
//! over the page.

use std::mem;

use bathynomos_controller::buttons::Button;

#[derive(Debug)]
pub struct Choices<C> {
    /// One at least.
    all: Vec<C>,
    focus: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step<C> {
    Done,
    Nowhere,
    Choose(C),
    Leave,
}

impl<C: Copy + PartialEq> Choices<C> {
    pub fn new(all: impl IntoIterator<Item = C>) -> Self {
        Self {
            all: all.into_iter().collect(),
            focus: 0,
        }
    }

    pub fn all(&self) -> &[C] {
        &self.all
    }

    pub fn focus(&self) -> usize {
        self.focus
    }

    /// The one that has the focus.
    pub fn held(&self) -> Option<C> {
        self.all.get(self.focus).copied()
    }

    /// Puts the focus on the one at this place. False when there is none.
    pub fn point(&mut self, place: usize) -> bool {
        let is_there = place < self.all.len();
        if is_there {
            self.focus = place;
        }
        is_there
    }

    /// Puts the focus on this one. The one that does the opposite takes its place
    /// once it is gone.
    pub fn hold(&mut self, choice: Option<C>) {
        let kind = |choice: &C| mem::discriminant(choice);
        let same = self.all.iter().position(|it| Some(*it) == choice);
        let opposite = || {
            let mut kinds = self.all.iter().map(kind);
            kinds.position(|it| Some(it) == choice.as_ref().map(kind))
        };
        self.focus = same.or_else(opposite).unwrap_or_default();
    }

    pub fn press(&mut self, button: Button) -> Step<C> {
        match button {
            Button::Up if self.focus > 0 => self.focus -= 1,
            Button::Down if self.focus + 1 < self.all.len() => self.focus += 1,
            Button::Confirm => return self.held().map_or(Step::Nowhere, Step::Choose),
            Button::Back | Button::Menu => return Step::Leave,
            _ => return Step::Nowhere,
        }
        Step::Done
    }
}
