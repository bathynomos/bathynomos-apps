//! What the books are called. Files are named in many ways, and servers often
//! give those names as titles: what they mean is found here, once.

/// The words before a number, in small letters.
const VOLUME: [&str; 8] = ["volume", "tome", "vol", "band", "tomo", "livre", "t", "v"];
const CHAPTER: [&str; 9] = [
    "chapter", "chapitre", "episode", "épisode", "chap", "ch", "ep", "c", "#",
];

/// The articles that are put after a title to sort it by its first word.
const ARTICLES: [&str; 6] = ["The", "An", "A", "Les", "Le", "La"];
/// The small words of a name: "Hugo de la Tour and Ada Morel".
const PARTICLES: [&str; 9] = ["&", "and", "et", "de", "la", "du", "van", "von", "der"];

/// The words that say in what form a series is collected, which ends its name.
const EDITIONS: [&str; 6] = [
    "Omnibus Companion",
    "Omnibus",
    "Compendium",
    "Deluxe Edition",
    "Epic Collection",
    "Masterworks",
];

/// What the name of a series tells, as collections are named: "Lantern Omnibus, The
/// (Orchard, 2019-2021)", or "Lantern by Ada Morel (Orchard, 2019)".
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Heading {
    pub title: String,
    pub authors: Vec<String>,
    /// "Omnibus", in small letters or not as the name has it.
    pub edition: Option<String>,
    /// The first year of these books, and not of what they collect.
    pub year: Option<i16>,
}

impl Heading {
    pub fn read(name: &str) -> Self {
        let name = name.trim();
        // What follows the year tells who made the file.
        let (named, publisher, year) = match dated(name) {
            Some((named, publisher, year)) => (named, publisher, Some(year)),
            None => (without_range(name), "", None),
        };
        let (whole, edition) = without_edition(&upright(named.trim_end_matches([' ', ',', '-'])));
        // Else "by" may well be of the title.
        let is_credited = edition.is_some() || !publisher.is_empty();
        let credited = whole
            .rsplit_once(" by ")
            .or_else(|| whole.rsplit_once(" By "));
        let credited = credited.filter(|_| is_credited).and_then(|(title, names)| {
            let authors = authors(names)?;
            (authors.len() > 1 || names.contains(' ') || edition.is_some())
                .then(|| (without_edition(title), authors))
        });
        let ((title, before), authors) =
            credited.unwrap_or_else(|| ((whole.clone(), None), Vec::new()));
        Self {
            title: upright(&title),
            authors,
            edition: edition.or(before),
            year,
        }
    }
}

/// What comes before the first brackets that hold a year, what is there before it,
/// and the year.
fn dated(name: &str) -> Option<(&str, &str, i16)> {
    name.match_indices('(').find_map(|(open, _)| {
        let before = name.get(..open)?.trim_end();
        let (within, _) = name.get(open + 1..)?.split_once(')')?;
        let (at, year) = within
            .match_indices(|c: char| c.is_ascii_digit())
            .find_map(|(at, _)| {
                let is_start = !within.get(..at)?.ends_with(char::is_alphanumeric);
                let digits = within.get(at..)?;
                let end = digits
                    .find(|c: char| !c.is_ascii_digit())
                    .unwrap_or(digits.len());
                let year = digits.get(..end)?.parse().ok()?;
                (is_start && (1800..2100).contains(&year)).then_some((at, year))
            })?;
        let publisher = within.get(..at)?.trim_end_matches([' ', ',']);
        (!before.is_empty()).then_some((before, publisher, year))
    })
}

/// A title without the word for its edition at the end, unless it has no other.
fn without_edition(title: &str) -> (String, Option<String>) {
    match edition(title).filter(|(rest, _)| !rest.is_empty()) {
        Some((rest, edition)) => (rest.to_owned(), Some(edition.to_owned())),
        None => (title.to_owned(), None),
    }
}

/// The word for its edition that a title ends with, and what is before it.
fn edition(title: &str) -> Option<(&str, &str)> {
    EDITIONS.iter().find_map(|edition| {
        let start = title.len().checked_sub(edition.len())?;
        let (rest, last) = title.split_at_checked(start)?;
        let is_word = rest.is_empty() || rest.ends_with(' ');
        let is_edition = is_word && last.eq_ignore_ascii_case(edition);
        is_edition.then_some((rest.trim_end_matches([' ', '-', ',']), last))
    })
}

/// A name without which books it has, at the end: "(01-03)".
fn without_range(name: &str) -> &str {
    let range = name.strip_suffix(')').and_then(|it| it.rsplit_once('('));
    let is_range = |range: &str| {
        range
            .chars()
            .all(|c| c.is_ascii_digit() || "-–.".contains(c))
    };
    match range {
        Some((before, range)) if !before.is_empty() && is_range(range) && dated(name).is_none() => {
            before.trim_end()
        }
        _ => name,
    }
}

/// `None` when this is not made of names.
fn authors(names: &str) -> Option<Vec<String>> {
    let is_name = |word: &str| PARTICLES.contains(&word) || word.starts_with(char::is_uppercase);
    let words: Vec<&str> = names.split_whitespace().collect();
    if words.is_empty() || !words.iter().all(|word| is_name(word)) {
        return None;
    }
    let names = words.join(" ").replace(" & ", ",").replace(" and ", ",");
    let names = names.split(',').map(|name| name.trim().to_owned());
    Some(names.filter(|name| !name.is_empty()).collect())
}

/// A title with its article first, as it is said.
fn upright(title: &str) -> String {
    match title.rsplit_once(", ") {
        Some((rest, article)) if ARTICLES.contains(&article) => format!("{article} {rest}"),
        _ => title.to_owned(),
    }
}

/// A title without its article, which does not count in alphabetical order.
fn sorted(title: &str) -> &str {
    let (first, rest) = title.split_once(' ').unwrap_or(("", title));
    if ARTICLES.contains(&first) {
        rest
    } else {
        title
    }
}

/// Puts titles in alphabetical order.
pub fn title_order(a: &str, b: &str) -> std::cmp::Ordering {
    order(sorted(a), sorted(b))
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Kind {
    /// Its title is all that is known.
    #[default]
    Other,
    Volume,
    Chapter,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Name {
    pub kind: Kind,
    /// As it is read: "3", or "12.5".
    pub number: String,
    /// Empty when there is only a number.
    pub title: String,
}

impl Name {
    pub fn volume(number: &str) -> Self {
        Self {
            kind: Kind::Volume,
            number: plain(number),
            title: String::new(),
        }
    }

    pub fn chapter(number: &str) -> Self {
        Self {
            kind: Kind::Chapter,
            number: plain(number),
            title: String::new(),
        }
    }

    pub fn titled(title: &str) -> Self {
        Self {
            title: title.to_owned(),
            ..Self::default()
        }
    }

    /// The name of a file without its extension, or a title made from it, among
    /// those of `series`.
    pub fn read(name: &str, series: &str) -> Self {
        let tidy = tidy(name);
        let rest = after_series(&tidy, series);
        let Some((kind, number, title)) = numbered(rest).or_else(|| numbered_within(rest)) else {
            let title = without_credit(rest);
            return Self::titled(if title.is_empty() { series } else { title });
        };
        let title = without_credit(title);
        Self {
            kind,
            number: plain(number),
            title: title
                .trim_matches([' ', '-', '–', ':', ','])
                .trim_start_matches('.')
                .to_owned(),
        }
    }

    /// The same, with the number that may be told beside a title that has none.
    pub fn told(title: &str, series: &str, number: &str) -> Self {
        let name = Self::read(title, series);
        let is_number = number.starts_with(|c: char| c.is_ascii_digit());
        if is_number && name.number.is_empty() && name.title != series {
            return Self {
                title: name.title,
                ..Self::volume(number)
            };
        }
        name
    }
}

/// Without what is between brackets, which tells who made the file, nor the
/// signs that stand for spaces.
fn tidy(name: &str) -> String {
    let mut depth = 0_usize;
    let kept: String = name
        .chars()
        .filter(|c| match c {
            '(' | '[' | '{' => {
                depth += 1;
                false
            }
            ')' | ']' | '}' => {
                depth = depth.saturating_sub(1);
                false
            }
            _ => depth == 0,
        })
        .map(|c| if c == '_' { ' ' } else { c })
        .collect();
    let words: Vec<&str> = kept.split_whitespace().collect();
    if words.is_empty() {
        return name.trim().to_owned();
    }
    words.join(" ")
}

/// What is left once who made it and its edition are, which the name of the series
/// tells already.
fn without_credit(rest: &str) -> &str {
    let rest = rest.trim_matches([' ', '-']);
    let rest = edition(rest).map_or(rest, |(rest, _)| rest);
    let names = rest.get(..3).filter(|by| by.eq_ignore_ascii_case("by "));
    let names = names.and_then(|by| rest.get(by.len()..));
    if names.is_some_and(|names| authors(names).is_some()) {
        return "";
    }
    rest
}

/// What follows the title of the series, whatever the place of its article. The name
/// of a collection may come first: "Orchard Classics - The Lantern 2".
fn after_series<'a>(name: &'a str, series: &str) -> &'a str {
    let series = tidy(series);
    let bare = sorted(&series);
    let parts = name.match_indices(" - ").map(|(at, dash)| at + dash.len());
    let parts = [0].into_iter().chain(parts);
    let mut parts = parts.filter_map(|start| name.get(start..));
    let found = parts.find_map(|part| {
        let title = sorted(part);
        let rest = after(title, bare);
        if rest == title {
            let holds = title.to_lowercase().contains(&bare.to_lowercase());
            return (holds && part != name).then_some(part);
        }
        // "Lantern, The 2"
        let article = ARTICLES.iter().find_map(|article| {
            let rest = title.get(bare.len()..)?.strip_prefix(", ")?;
            rest.strip_prefix(article)
                .filter(|rest| rest.is_empty() || rest.starts_with(' '))
        });
        Some(article.map_or(rest, str::trim_start))
    });
    found.unwrap_or_else(|| match name.split_once(" - ") {
        Some((collection, rest)) if edition(collection).is_some() => rest,
        _ => name,
    })
}

fn after<'a>(name: &'a str, series: &str) -> &'a str {
    let mut rest = name.chars();
    for expected in series.chars() {
        let found = rest.next();
        if !found.is_some_and(|c| c.to_lowercase().eq(expected.to_lowercase())) {
            return name;
        }
    }
    let rest = rest.as_str();
    // "Bones" is not in the series "Bone".
    if rest.starts_with(char::is_alphanumeric) {
        return name;
    }
    rest.trim_start_matches([' ', '-', '–', ':', '.', ','])
}

/// The number that a name starts with, what it counts, and what follows.
fn numbered(name: &str) -> Option<(Kind, &str, &str)> {
    let starts = |words: &[&str]| {
        words.iter().find_map(|word| {
            let head = name.get(..word.len())?;
            if head.to_lowercase() != *word {
                return None;
            }
            let rest = name.get(word.len()..)?;
            let rest = rest.trim_start_matches(['.', ' ']);
            rest.starts_with(|c: char| c.is_ascii_digit())
                .then_some(rest)
        })
    };
    let (kind, rest) = if let Some(rest) = starts(&VOLUME) {
        (Kind::Volume, rest)
    } else if let Some(rest) = starts(&CHAPTER) {
        (Kind::Chapter, rest)
    } else {
        // A number alone: most series are cut in volumes.
        (Kind::Volume, name)
    };
    let digits = rest
        .find(|c: char| !c.is_ascii_digit() && c != '.')
        .unwrap_or(rest.len());
    let (number, title) = rest.split_at(digits);
    let number = number.trim_end_matches('.');
    // "2001 Nights" and "20th Century Boys" are titles.
    let ends = title.is_empty() || title.starts_with([' ', '-', '–', ':', ',']);
    let is_word = title.starts_with(' ') && rest.len() == name.len();
    let is_title = is_word && !title.trim_start().starts_with(['-', '–', ':']);
    (!number.is_empty() && ends && !is_title).then_some((kind, number, title))
}

/// The number after the title of a book, which another may follow: "Tower v02 - The
/// Fall".
fn numbered_within(name: &str) -> Option<(Kind, &str, &str)> {
    let after_edition = || {
        let (before, number) = name.rsplit_once(' ')?;
        let is_number = number.chars().all(|c| c.is_ascii_digit());
        (is_number && edition(before).is_some()).then_some((Kind::Volume, number, before))
    };
    numbered_last(name).or_else(after_edition).or_else(|| {
        let (first, second) = name.split_once(" - ")?;
        let (kind, number, _) = numbered_last(first)?;
        Some((kind, number, second))
    })
}

/// The number that a name ends with, after a word that says what it counts.
fn numbered_last(name: &str) -> Option<(Kind, &str, &str)> {
    let name = name.trim_end_matches([' ', '-']);
    let start = name.trim_end_matches(|c: char| c.is_ascii_digit()).len();
    let (before, number) = name.split_at(start);
    if number.is_empty() {
        return None;
    }
    let ends = |words: &[&str]| {
        words.iter().find_map(|word| {
            // "Model T 100" has no volume.
            let apart = before.trim_end_matches(['.', ' ']);
            let head = if word.chars().count() > 1 {
                apart
            } else {
                before
            };
            let start = head.len().checked_sub(word.len())?;
            let title = head.get(..start)?;
            let is_word = head.get(start..)?.to_lowercase() == *word;
            (is_word && title.ends_with(' ')).then_some(title)
        })
    };
    ends(&VOLUME)
        .map(|title| (Kind::Volume, number, title))
        .or_else(|| ends(&CHAPTER).map(|title| (Kind::Chapter, number, title)))
}

/// Without the zeros that only put files in order.
fn plain(number: &str) -> String {
    let (whole, part) = number.split_once('.').unwrap_or((number, ""));
    let whole = whole.trim_start_matches('0');
    let whole = if whole.is_empty() { "0" } else { whole };
    match part.trim_end_matches('0') {
        "" => whole.to_owned(),
        part => format!("{whole}.{part}"),
    }
}

/// Puts names in the order in which people count: "2" before "10".
pub fn order(a: &str, b: &str) -> std::cmp::Ordering {
    let (mut a, mut b) = (a, b);
    loop {
        let (first, second) = (chunk(&mut a), chunk(&mut b));
        let order = match (first, second) {
            (None, None) => return std::cmp::Ordering::Equal,
            (None, _) => return std::cmp::Ordering::Less,
            (_, None) => return std::cmp::Ordering::Greater,
            (Some(first), Some(second)) => {
                if first.starts_with(is_digit) && second.starts_with(is_digit) {
                    let (first, second) = (
                        first.trim_start_matches('0'),
                        second.trim_start_matches('0'),
                    );
                    first.len().cmp(&second.len()).then(first.cmp(second))
                } else {
                    first.to_lowercase().cmp(&second.to_lowercase())
                }
            }
        };
        if order.is_ne() {
            return order;
        }
    }
}

fn is_digit(c: char) -> bool {
    c.is_ascii_digit()
}

/// Takes the digits, or the rest, that `text` starts with.
fn chunk<'a>(text: &mut &'a str) -> Option<&'a str> {
    let first = text.chars().next()?;
    let end = text
        .find(|c| is_digit(c) != is_digit(first))
        .unwrap_or(text.len());
    let (chunk, rest) = text.split_at(end);
    *text = rest;
    Some(chunk)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_is_read_as_people_do() {
        use Kind::{Chapter, Other, Volume};
        for (name, series, kind, number, title) in [
            ("Blake T01", "Blake", Volume, "1", ""),
            (
                "Blake - Tome 12 - The Tower (2019) [Scan]",
                "Blake",
                Volume,
                "12",
                "The Tower",
            ),
            ("blake v003", "Blake", Volume, "3", ""),
            ("Blake 04", "Blake", Volume, "4", ""),
            ("Blake Chapter 10.50", "Blake", Chapter, "10.5", ""),
            ("Blake #7", "Blake", Chapter, "7", ""),
            ("Blake_c001_The_start", "Blake", Chapter, "1", "The start"),
            ("Vol.2", "Blake", Volume, "2", ""),
            ("01 - The start", "Blake", Volume, "1", "The start"),
            ("Blakes", "Blake", Other, "", "Blakes"),
            ("Blake", "Blake", Other, "", "Blake"),
            ("2001 Nights", "Stories", Other, "", "2001 Nights"),
            ("20th Century", "Stories", Other, "", "20th Century"),
            ("Tomorrow", "Stories", Other, "", "Tomorrow"),
            ("(untitled)", "Stories", Other, "", "(untitled)"),
            ("Épisode 3", "Blake", Chapter, "3", ""),
            ("Blake Omnibus v01 (2019)", "Blake", Volume, "1", ""),
            (
                "Blake By Lin & Morel Omnibus v02 - (2019)",
                "Blake",
                Volume,
                "2",
                "",
            ),
            ("Blake Omnibus 003 (2019)", "Blake", Volume, "3", ""),
            ("Red Masterworks - Bo v04", "Blake", Volume, "4", "Bo"),
            ("The Lantern v02 (2019)", "Lantern", Volume, "2", ""),
            ("Classics - The Lantern v04", "Lantern", Volume, "4", ""),
            (
                "Classics - The Red Lantern v04",
                "Lantern",
                Volume,
                "4",
                "The Red Lantern",
            ),
            (
                "Classics - Blake v01 - The Tower (2021)",
                "Blake",
                Volume,
                "1",
                "The Tower",
            ),
            (
                "Blake - The Tower - Vol. 2",
                "Blake",
                Volume,
                "2",
                "The Tower",
            ),
            (
                "Lantern, The v02 (Orchard, 2019)",
                "The Lantern",
                Volume,
                "2",
                "",
            ),
            (
                "Blake by Ada Morel v03 (Orchard, 2019)",
                "Blake",
                Volume,
                "3",
                "",
            ),
            (
                "Lantern, The by Ada Morel (Orchard, 2019)",
                "The Lantern",
                Other,
                "",
                "The Lantern",
            ),
            ("Blake 02", "Blake (Colour)", Volume, "2", ""),
            ("Model T 100", "Stories", Other, "", "Model T 100"),
        ] {
            let expected = Name {
                kind,
                number: number.to_owned(),
                title: title.to_owned(),
            };
            assert_eq!(Name::read(name, series), expected, "{name}");
        }
    }

    #[test]
    fn the_name_of_a_series_tells_who_and_when() {
        let omnibus = Some("Omnibus");
        for (name, title, authors, edition, year) in [
            ("Blake", "Blake", &[][..], None, None),
            ("Alone (2020)", "Alone", &[], None, Some(2020)),
            ("Alone (2019-2021) [Scan]", "Alone", &[], None, Some(2019)),
            (
                "Alone (Orchard 2020-...) (01-...)",
                "Alone",
                &[],
                None,
                Some(2020),
            ),
            (
                "Alone Omnibus, (Orchard, 2020)",
                "Alone",
                &[],
                omnibus,
                Some(2020),
            ),
            (
                "Lantern Omnibus, The (2023-2024) (01-03) ",
                "The Lantern",
                &[],
                omnibus,
                Some(2023),
            ),
            (
                "Lantern, The by Ada Morel (Orchard, 2019)",
                "The Lantern",
                &["Ada Morel"],
                None,
                Some(2019),
            ),
            (
                "Blake by Morel & Lin Jr. Omnibus (2025-2026)",
                "Blake",
                &["Morel", "Lin Jr."],
                omnibus,
                Some(2025),
            ),
            (
                "Blake - The Tower By Morel Omnibus (Orchard, 2025)",
                "Blake - The Tower",
                &["Morel"],
                omnibus,
                Some(2025),
            ),
            (
                "Blake by Hugo de la Tour, Bo Lin and Ada Morel (Orchard, 2019)",
                "Blake",
                &["Hugo de la Tour", "Bo Lin", "Ada Morel"],
                None,
                Some(2019),
            ),
            // These words are of the title.
            ("Side by Side (2020)", "Side by Side", &[], None, Some(2020)),
            (
                "Stand by Me (Orchard, 2020)",
                "Stand by Me",
                &[],
                None,
                Some(2020),
            ),
            (
                "Lost by a Hair (Orchard, 2020)",
                "Lost by a Hair",
                &[],
                None,
                Some(2020),
            ),
            ("Omnibus", "Omnibus", &[], None, None),
            (
                "Lantern Omnibus, The (06)",
                "The Lantern",
                &[],
                omnibus,
                None,
            ),
            // Two series that would not be told apart otherwise.
            ("Blake (Colour)", "Blake (Colour)", &[], None, None),
            ("(2020)", "(2020)", &[], None, None),
            ("Hall (Room 9999)", "Hall (Room 9999)", &[], None, None),
        ] {
            let expected = Heading {
                title: title.to_owned(),
                authors: authors.iter().map(|&it| it.to_owned()).collect(),
                edition: edition.map(str::to_owned),
                year,
            };
            assert_eq!(Heading::read(name), expected, "{name}");
        }
    }

    #[test]
    fn articles_do_not_count_in_the_order_of_titles() {
        let mut titles = ["Zed", "The Lantern", "Blake 10", "A Tower", "Blake 2"];
        titles.sort_by(|a, b| title_order(a, b));
        assert_eq!(
            titles,
            ["Blake 2", "Blake 10", "The Lantern", "A Tower", "Zed"]
        );
    }

    #[test]
    fn numbers_are_in_order() {
        let mut names = ["p10", "P2", "p1b", "p01", "cover", "p"];
        names.sort_by(|a, b| order(a, b));
        assert_eq!(names, ["cover", "p", "p01", "p1b", "P2", "p10"]);
    }
}
