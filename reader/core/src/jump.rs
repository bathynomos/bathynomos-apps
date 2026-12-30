//! Where the reader was before a jump in a book.

/// How many pages are read in a row where a jump led before it is where the reader
/// wants to be.
const SETTLED: usize = 3;

/// The place that a jump left, for as long as the reader may want it back.
#[derive(Debug, Clone)]
pub(crate) struct Origin<P> {
    place: Option<P>,
    /// How many pages were read in a row since the last jump.
    read: usize,
}

impl<P> Default for Origin<P> {
    fn default() -> Self {
        Self {
            place: None,
            read: 0,
        }
    }
}

impl<P: Copy> Origin<P> {
    pub fn place(&self) -> Option<P> {
        self.place
    }

    /// Several jumps to find a page leave the place of the first one.
    pub fn jump_from(&mut self, place: P) {
        self.place.get_or_insert(place);
        self.read = 0;
    }

    pub fn turn(&mut self, forward: bool) {
        self.read = if forward { self.read + 1 } else { 0 };
        if self.read >= SETTLED {
            self.place = None;
        }
    }

    pub fn forget(&mut self) {
        self.place = None;
    }
}
