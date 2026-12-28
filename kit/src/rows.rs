//! Rows of cards, one under the other, and where the focus is among them: a home.

use bathynomos_controller::buttons::Button;

use crate::grid::LEAP;

/// A row of cards.
pub trait Row {
    /// How many cards there are.
    fn count(&self) -> usize;

    /// Whether it is about the same, whatever its cards are now.
    fn is_like(&self, other: &Self) -> bool;
}

#[derive(Debug, Clone)]
pub struct Rows<R> {
    rows: Vec<R>,
    row: usize,
    /// The card that has the focus in each row, or gets it back.
    columns: Vec<usize>,
}

impl<R> Default for Rows<R> {
    fn default() -> Self {
        Self {
            rows: Vec::new(),
            row: 0,
            columns: Vec::new(),
        }
    }
}

impl<R: Row> Rows<R> {
    pub fn all(&self) -> &[R] {
        &self.rows
    }

    /// The row that has the focus, or gets it back.
    pub fn row(&self) -> usize {
        self.row
    }

    /// The card of a row that has the focus, or gets it back.
    pub fn column(&self, row: usize) -> usize {
        self.columns.get(row).copied().unwrap_or_default()
    }

    /// The row that has the focus, and the place of its card.
    pub fn focused(&self) -> Option<(&R, usize)> {
        Some((self.rows.get(self.row)?, self.column(self.row)))
    }

    pub fn go_to_start(&mut self) {
        self.row = 0;
    }

    /// Gives the focus to a card. False when it is not there.
    pub fn point(&mut self, row: usize, column: usize) -> bool {
        let is_there = self.rows.get(row).is_some_and(|it| column < it.count());
        if is_there {
            self.row = row;
            self.columns[row] = column;
        }
        is_there
    }

    /// Changes the rows. The focus stays on what it was on, or goes to its neighbour;
    /// `find` tells where a card of a row is among those that the row has now.
    pub fn renew(&mut self, rows: Vec<R>, find: impl Fn(&R, usize, &R) -> Option<usize>) {
        let columns = rows
            .iter()
            .map(|row| {
                let before = self.rows.iter().position(|old| old.is_like(row));
                let place = before.map_or(0, |before| {
                    let column = self.columns[before];
                    find(&self.rows[before], column, row).unwrap_or(column)
                });
                place.min(row.count().saturating_sub(1))
            })
            .collect();
        let (passed, others) = self.rows.split_at(self.row.min(self.rows.len()));
        let mut near = others.iter().chain(passed.iter().rev());
        let row = near.find_map(|old| rows.iter().position(|row| old.is_like(row)));
        *self = Self {
            row: row.unwrap_or_default(),
            rows,
            columns,
        };
    }

    /// Moves the focus, and tells whether it did.
    pub fn press(&mut self, button: Button) -> bool {
        let (row, column) = (self.row, self.column(self.row));
        let last = self.rows.len().saturating_sub(1);
        let (row, column) = match button {
            Button::Up if row > 0 => (row - 1, None),
            Button::Down if row < last => (row + 1, None),
            Button::Previous if row > 0 => (row.saturating_sub(LEAP), None),
            Button::Next if row < last => ((row + LEAP).min(last), None),
            Button::Left if column > 0 => (row, Some(column - 1)),
            Button::Right => (row, Some(column + 1)),
            _ => return false,
        };
        self.point(row, column.unwrap_or_else(|| self.column(row)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Its name, and its cards.
    struct Line(char, &'static str);

    impl Row for Line {
        fn count(&self) -> usize {
            self.1.len()
        }

        fn is_like(&self, other: &Self) -> bool {
            self.0 == other.0
        }
    }

    fn renew(rows: &mut Rows<Line>, lines: Vec<Line>) {
        rows.renew(lines, |old, column, new| {
            new.1.find(&old.1[column..=column])
        });
    }

    fn rows() -> Rows<Line> {
        let mut rows = Rows::default();
        renew(
            &mut rows,
            vec![Line('a', "123"), Line('b', "45"), Line('c', "6789")],
        );
        rows
    }

    fn go(rows: &mut Rows<Line>, buttons: &[Button]) -> (char, char) {
        for button in buttons {
            rows.press(*button);
        }
        let (line, column) = rows.focused().unwrap_or((&Line('-', "-"), 0));
        (line.0, char::from(line.1.as_bytes()[column]))
    }

    #[test]
    fn each_row_keeps_its_card() {
        use Button::{Down, Left, Next, Previous, Right, Up};
        let mut rows = rows();
        assert_eq!(go(&mut rows, &[Right, Right, Right]), ('a', '3'));
        assert_eq!(go(&mut rows, &[Down, Left]), ('b', '4'));
        assert_eq!(go(&mut rows, &[Up]), ('a', '3'));
        assert_eq!(go(&mut rows, &[Next, Right]), ('c', '7'));
        assert!(!rows.press(Down) && !rows.press(Next));
        assert_eq!(go(&mut rows, &[Previous]), ('a', '3'));
        assert!(!rows.press(Up) && !rows.press(Previous));
    }

    #[test]
    fn the_focus_stays_on_its_card_or_goes_to_a_neighbour() {
        let mut rows = rows();
        assert!(rows.point(1, 1) && !rows.point(1, 2) && !rows.point(3, 0));
        renew(&mut rows, vec![Line('n', "0"), Line('b', "954")]);
        assert_eq!(go(&mut rows, &[]), ('b', '5'));
        renew(&mut rows, vec![Line('n', "0"), Line('b', "9")]);
        assert_eq!(go(&mut rows, &[]), ('b', '9'));
        renew(&mut rows, vec![Line('n', "0")]);
        assert_eq!(go(&mut rows, &[]), ('n', '0'));
        renew(&mut rows, Vec::new());
        assert!(rows.focused().is_none() && !rows.press(Button::Down));
    }
}
