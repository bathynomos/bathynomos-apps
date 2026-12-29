//! What the books are called. Files are named in many ways, and servers often
//! give those names as titles: what they mean is found here, once.

/// The words before a number, in small letters.
const VOLUME: [&str; 8] = ["volume", "tome", "vol", "band", "tomo", "livre", "t", "v"];
const CHAPTER: [&str; 9] = [
    "chapter", "chapitre", "episode", "épisode", "chap", "ch", "ep", "c", "#",
];

/// What else is counted between brackets, beside the volumes and the chapters.
const COUNTED: [&str; 4] = ["issue", "page", "no", "n°"];

/// The articles that are put after a title to sort it by its first word.
const ARTICLES: [&str; 6] = ["The", "An", "A", "Les", "Le", "La"];
/// The small words of a name: "Hugo de la Tour and Ada Morel".
const PARTICLES: [&str; 9] = ["&", "and", "et", "de", "la", "du", "van", "von", "der"];

/// The words that say in what form a series is collected, which end its name.
const EDITIONS: [&str; 3] = ["Omnibus", "Compendium", "Deluxe Edition"];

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
        let (named, publisher, year, note) = match dated(name) {
            Some((named, publisher, year, note)) => (named, publisher, Some(year), note),
            None => (without_range(name), "", None, String::new()),
        };
        let whole = upright(named.trim_end_matches([' ', ',', '-']));
        let (title, edition) = without_edition(&whole);
        // Else "by" may well be of the title.
        let is_credited = edition.is_some() || !publisher.is_empty();
        let (title, names) = credited(title)
            .filter(|_| is_credited)
            .unwrap_or((title, Vec::new()));
        let (title, before) = without_edition(title);
        Self {
            title: upright(title) + &note,
            authors: names,
            edition: edition.or(before).map(str::to_owned),
            year,
        }
    }
}

/// What comes before the brackets that hold a year at the end of a name, what they
/// say before it, the year, and what other brackets add: "(Orchard, 2019) (Colour)".
fn dated(name: &str) -> Option<(&str, &str, i16, String)> {
    let mut rest = name;
    let mut notes = Vec::new();
    while let Some((before, within)) = last_brackets(rest) {
        if let Some((publisher, year)) = published(within) {
            notes.reverse();
            return Some((before, publisher, year, notes.concat()));
        }
        // Square ones tell who made the file.
        if rest.ends_with(')') && !is_range(within) {
            notes.push(format!(" ({within})"));
        }
        rest = before;
    }
    None
}

/// What the brackets that end a name hold, and what is before them.
fn last_brackets(name: &str) -> Option<(&str, &str)> {
    let (open, close) = match name.chars().last()? {
        ')' => ('(', ')'),
        ']' => ('[', ']'),
        _ => return None,
    };
    let mut depth = 0_usize;
    let start = name.char_indices().rev().find_map(|(at, c)| {
        if c == close {
            depth += 1;
        } else if c == open {
            depth -= 1;
        }
        (depth == 0).then_some(at)
    })?;
    let (before, brackets) = name.split_at(start);
    let within = brackets.strip_prefix(open)?.strip_suffix(close)?;
    let before = before.trim_end();
    (!before.is_empty()).then_some((before, within))
}

/// Which books there are: "01-03".
fn is_range(text: &str) -> bool {
    text.chars()
        .all(|c| c.is_ascii_digit() || "-–.".contains(c))
}

/// Who published a series, and the first of its years, if only that is said.
fn published(text: &str) -> Option<(&str, i16)> {
    let start = text
        .trim_end_matches(|c: char| c.is_ascii_digit() || " -–.".contains(c))
        .len();
    let (publisher, years) = text.split_at(start);
    let years = years.trim_start();
    let end = years.find(|c: char| !c.is_ascii_digit());
    let year = year(years.get(..end.unwrap_or(years.len()))?)?;
    let publisher = publisher.trim_end_matches([' ', ',']);
    // "(Chapters 1900-1950)"
    let counted = publisher.to_lowercase();
    let counted = counted.trim_end_matches(['s', '.']);
    let mut counts = VOLUME.iter().chain(&CHAPTER).chain(&COUNTED);
    let is_count = counts.any(|it| *it == counted);
    let is_apart = start == 0 || text.get(start..)?.starts_with(' ');
    (is_apart && !is_count).then_some((publisher, year))
}

/// The year that is written so, if books were made then.
pub fn year(text: &str) -> Option<i16> {
    text.parse().ok().filter(|year| (1800..2100).contains(year))
}

/// A title without the word for its edition at the end, unless it has no other.
fn without_edition(title: &str) -> (&str, Option<&str>) {
    let found = EDITIONS.iter().find_map(|edition| {
        let start = title.len().checked_sub(edition.len())?;
        let (rest, last) = title.split_at_checked(start)?;
        let is_edition = rest.ends_with(' ') && last.eq_ignore_ascii_case(edition);
        is_edition.then_some((rest.trim_end_matches([' ', '-', ',', ':']), Some(last)))
    });
    found
        .filter(|(rest, _)| !rest.is_empty())
        .unwrap_or((title, None))
}

/// A name without which books it has, at the end: "(01-03)".
fn without_range(name: &str) -> &str {
    match last_brackets(name) {
        Some((before, range)) if is_range(range) => before,
        _ => name,
    }
}

/// A title without the names of its authors, and those: "Lantern by Ada Morel".
fn credited(text: &str) -> Option<(&str, Vec<String>)> {
    let (title, names) = text
        .rsplit_once(" by ")
        .or_else(|| text.rsplit_once(" By "))?;
    Some((title.trim_end_matches([' ', ',']), authors(names)?))
}

/// `None` when this is not made of names. A word alone is none: "Stand by Me".
fn authors(names: &str) -> Option<Vec<String>> {
    let is_capital = |word: &str| word.starts_with(char::is_uppercase);
    let words: Vec<&str> = names.split_whitespace().collect();
    if !words
        .iter()
        .all(|it| PARTICLES.contains(it) || is_capital(it))
    {
        return None;
    }
    let mut names = words.join(" ");
    for and in [" & ", " and ", " et "] {
        names = names.replace(and, ",");
    }
    let names = names.split(',').map(|name| name.trim().to_owned());
    let names: Vec<String> = names.filter(|name| !name.is_empty()).collect();
    let are_names = names.iter().all(|it| it.split(' ').any(is_capital));
    let is_word = names.len() == 1 && !names.iter().any(|it| it.contains(' '));
    (!names.is_empty() && are_names && !is_word).then_some(names)
}

/// A title with its article first, as it is said.
fn upright(title: &str) -> String {
    match title.rsplit_once(", ") {
        Some((rest, article)) if ARTICLES.contains(&article) => format!("{article} {rest}"),
        _ => title.to_owned(),
    }
}

/// A title without its article, which does not count in alphabetical order.
pub fn without_article(title: &str) -> &str {
    if let Some(rest) = ["L'", "L’"].iter().find_map(|it| title.strip_prefix(it)) {
        return rest;
    }
    let (first, rest) = title.split_once(' ').unwrap_or(("", title));
    if ARTICLES.contains(&first) {
        rest
    } else {
        title
    }
}

/// What follows a name after a comma without being its start.
const SUFFIXES: [&str; 14] = [
    "Jr", "Jr.", "Sr", "Sr.", "II", "III", "IV", "MD", "M.D.", "PhD", "Ph.D.", "Inc.", "Ltd",
    "Ltd.",
];

/// Those who wrote a book, as they are said: "Morel, Ada" is Ada Morel.
pub fn people(names: &[String]) -> Vec<String> {
    let said = names.iter().map(|name| match name.split_once(", ") {
        Some((last, first)) if !first.contains(',') && !SUFFIXES.contains(&first) => {
            format!("{first} {last}")
        }
        _ => name.clone(),
    });
    said.collect()
}

/// Puts titles in alphabetical order.
pub fn title_order(a: &str, b: &str) -> std::cmp::Ordering {
    order(without_article(a), without_article(b))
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

    /// The name of a file without its extension, or a title made from it, among those
    /// of the series that has this name.
    pub fn read(name: &str, series: &str) -> Self {
        let tidy = tidy(name);
        let of = Heading::read(series);
        let rest = after_series(&tidy, series, &of);
        if let Some((kind, number, title)) =
            numbered(rest).or_else(|| numbered(after_edition(rest)))
        {
            return Self {
                kind,
                number: plain(number),
                title: apart(title).trim().to_owned(),
            };
        }
        numbered_within(rest, &of).unwrap_or_else(|| {
            let heading = Heading::read(name);
            let is_series = is_same(&self::tidy(&heading.title), &self::tidy(&of.title))
                && heading.edition == of.edition;
            Self::titled(match rest {
                _ if is_series => &of.title,
                "" => &tidy,
                rest => rest,
            })
        })
    }

    /// The same, with the number that may be told beside a title that has none.
    pub fn told(title: &str, series: &str, number: &str) -> Self {
        let name = Self::read(title, series);
        let is_number = number.starts_with(|c: char| c.is_ascii_digit());
        if is_number && name.number.is_empty() && title != series {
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

/// Whether two titles only differ by their articles and capitals.
fn is_same(a: &str, b: &str) -> bool {
    without_article(a).to_lowercase() == without_article(b).to_lowercase()
}

/// What follows the name of the series, or its title whatever the place of its article.
fn after_series<'a>(name: &'a str, series: &str, of: &Heading) -> &'a str {
    let title = tidy(&of.title);
    let rest = after(name, &tidy(series))
        .or_else(|| after(without_article(name), without_article(&title)));
    let Some(rest) = rest else {
        return name;
    };
    // "Lantern, The 2", and not "Lantern, The Beginning"
    let article = rest.strip_prefix(", ").and_then(|rest| {
        let (first, next) = rest.split_once(' ').unwrap_or((rest, ""));
        let ends = next.is_empty()
            || next.starts_with(['-', '–'])
            || next.starts_with("by ")
            || numbered(next).is_some();
        (ARTICLES.contains(&first) && ends).then_some(next)
    });
    apart(article.unwrap_or(rest))
}

/// What follows the word for the edition: "Omnibus 2".
fn after_edition(name: &str) -> &str {
    let edition = EDITIONS.iter().find_map(|edition| {
        let (first, rest) = name.split_at_checked(edition.len())?;
        (first.eq_ignore_ascii_case(edition) && !rest.starts_with(char::is_alphanumeric))
            .then_some(rest)
    });
    edition.map_or(name, apart)
}

/// What follows the title that a name starts with.
fn after<'a>(name: &'a str, title: &str) -> Option<&'a str> {
    let mut rest = name.chars();
    for expected in title.chars() {
        let found = rest.next()?;
        if !found.to_lowercase().eq(expected.to_lowercase()) {
            return None;
        }
    }
    let rest = rest.as_str();
    // "Bones" is not in the series "Bone".
    (!rest.starts_with(char::is_alphanumeric)).then_some(rest)
}

/// Without the signs between the parts of a name.
fn apart(rest: &str) -> &str {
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

/// The number after a title, which another may follow: "Tower v02 - The Fall".
fn numbered_within(name: &str, of: &Heading) -> Option<Name> {
    let parts: Vec<&str> = name.split(" - ").collect();
    let (at, (kind, number, before)) = parts
        .iter()
        .enumerate()
        .find_map(|(at, part)| Some((at, numbered_last(part)?)))?;
    let (first, rest) = parts.split_at(at);
    // The name of a collection may come first: "Orchard Classics - The Lantern v02".
    let first = if is_same(before, &tidy(&of.title)) {
        &[]
    } else {
        first
    };
    let before = [before].into_iter().filter(|it| !is_known(it, of));
    let titles = first.iter().copied().chain(before);
    let titles = titles.chain(rest.iter().skip(1).copied());
    let titles: Vec<&str> = titles.collect();
    Some(Name {
        kind,
        number: plain(number),
        title: titles.join(" - "),
    })
}

/// Whether this only tells what the name of the series does: who made it, and its
/// edition.
fn is_known(text: &str, of: &Heading) -> bool {
    let of_title = tidy(&of.title);
    let whole = format!("{of_title} {text}");
    let (title, _) = without_edition(&whole);
    let title = match credited(title) {
        Some((title, names)) if names == of.authors => title,
        _ => title,
    };
    text.is_empty() || is_same(text, &of_title) || is_same(title, &of_title)
}

/// The number that a name ends with, after a word that says what it counts.
fn numbered_last(name: &str) -> Option<(Kind, &str, &str)> {
    let name = name.trim_end_matches([' ', '-']);
    let start = name
        .trim_end_matches(|c: char| c.is_ascii_digit() || c == '.')
        .len();
    let (before, number) = name.split_at(start);
    let number = number.trim_matches('.');
    let before = before.trim_end_matches([' ', '.']);
    // "Model T5", "Vitamin C1" and "V8" are titles.
    let marks = [
        (
            Kind::Volume,
            &["volume", "Volume", "tome", "Tome", "vol", "Vol", "v"][..],
        ),
        (
            Kind::Chapter,
            &["chapter", "Chapter", "chapitre", "Chapitre", "#"][..],
        ),
    ];
    let (kind, title) = marks.into_iter().find_map(|(kind, words)| {
        let title = words.iter().find_map(|word| before.strip_suffix(word))?;
        Some((kind, title))
    })?;
    let is_apart = title.is_empty() || title.ends_with(' ');
    let is_number = number.starts_with(is_digit);
    (is_number && is_apart).then_some((kind, number, title.trim_end()))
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
    fn people_are_named_as_they_are_said() {
        let names = [
            "Morel, Ada",
            "Tolkien, J. R. R.",
            "Bo Lin",
            "Hugo Marin, Jr.",
            "Orchard House, Inc.",
        ];
        let said = people(&names.map(str::to_owned));
        assert_eq!(
            said,
            [
                "Ada Morel",
                "J. R. R. Tolkien",
                "Bo Lin",
                "Hugo Marin, Jr.",
                "Orchard House, Inc."
            ]
        );
    }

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
                "Blake by Lin & Morel Omnibus (2019)",
                Volume,
                "2",
                "",
            ),
            ("Blake Omnibus 003 (2019)", "Blake", Volume, "3", ""),
            ("Blake Omnibus 1 - Seed", "Blake", Volume, "1", "Seed"),
            (
                "Blake Omnibus - 03 - Seed",
                "Blake Omnibus",
                Volume,
                "3",
                "Seed",
            ),
            ("Blake Omnibus - Vol. 3", "Blake Omnibus", Volume, "3", ""),
            ("Blake Omnibus - Vol. 3", "Blake", Volume, "3", ""),
            ("Blake Omnibus: Seed", "Blake Omnibus", Other, "", "Seed"),
            ("Blake Omnibus", "Blake", Other, "", "Omnibus"),
            ("Blake Omnibus", "Blake Omnibus (2019)", Other, "", "Blake"),
            (
                "Lantern, The - 03 - Seed",
                "Lantern, The",
                Volume,
                "3",
                "Seed",
            ),
            (
                "Lantern, The - 03 - Seed",
                "The Lantern",
                Volume,
                "3",
                "Seed",
            ),
            (
                "Lantern Omnibus, The 3",
                "Lantern Omnibus, The",
                Volume,
                "3",
                "",
            ),
            (
                "Blake Omnibus (2019) (Digital)",
                "Blake Omnibus",
                Other,
                "",
                "Blake",
            ),
            ("Lantern, The v02", "Lantern", Volume, "2", ""),
            (
                "Classics - Blake v02 - Seed",
                "Blake (2019) (Colour)",
                Volume,
                "2",
                "Seed",
            ),
            ("Blake - The 100", "Blake", Other, "", "The 100"),
            ("A 01", "A", Volume, "1", ""),
            (
                "Blake - By Red Moon v03",
                "Blake",
                Volume,
                "3",
                "By Red Moon",
            ),
            (
                "01 - Blake in the Snow",
                "Blake",
                Volume,
                "1",
                "Blake in the Snow",
            ),
            (
                "Tome 5 - Blake - The End",
                "Blake",
                Volume,
                "5",
                "Blake - The End",
            ),
            ("Volume 5 - Oxygen", "X", Volume, "5", "Oxygen"),
            (
                "Blake 03 - By Moonlight",
                "Blake",
                Volume,
                "3",
                "By Moonlight",
            ),
            ("Blake - By Night", "Blake", Other, "", "By Night"),
            (
                "Tower - v02.5 - The Fall",
                "Blake",
                Volume,
                "2.5",
                "Tower - The Fall",
            ),
            ("Lantern, A New Hope", "Lantern", Other, "", "A New Hope"),
            ("Vitamin C1", "Stories", Other, "", "Vitamin C1"),
            ("Le Livre 3", "Stories", Other, "", "Le Livre 3"),
            ("The Lantern v02 (2019)", "Lantern", Volume, "2", ""),
            ("Classics - The Lantern v04", "Lantern", Volume, "4", ""),
            (
                "Classics - The Red Lantern v04",
                "Lantern",
                Volume,
                "4",
                "Classics - The Red Lantern",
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
                "Blake by Ada Morel (Orchard, 2019)",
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
                "Blake - The Tower By Ada Morel Omnibus (Orchard, 2025)",
                "Blake - The Tower",
                &["Ada Morel"],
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
            (
                "Blake by Hugo Lantz et Ada Morel (Orchard, 2019)",
                "Blake",
                &["Hugo Lantz", "Ada Morel"],
                None,
                Some(2019),
            ),
            (
                "Lantern: Omnibus (2019)",
                "Lantern",
                &[],
                omnibus,
                Some(2019),
            ),
            // These words are of the title.
            (
                "Stand by Me Omnibus (2020)",
                "Stand by Me",
                &[],
                omnibus,
                Some(2020),
            ),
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
            (
                "Blake (2019) (Tome 1) (Colour)",
                "Blake (Tome 1) (Colour)",
                &[],
                None,
                Some(2019),
            ),
            (
                "Blake (2019) (Colour) (01-03) [Scan]",
                "Blake (Colour)",
                &[],
                None,
                Some(2019),
            ),
            ("Blake (Orchard (US), 2019)", "Blake", &[], None, Some(2019)),
            ("Blake (Issue 1900)", "Blake (Issue 1900)", &[], None, None),
            ("Blake (2019) v01", "Blake (2019) v01", &[], None, None),
            ("Blake (1920px)", "Blake (1920px)", &[], None, None),
            (
                "Blake (1999 Avenue)",
                "Blake (1999 Avenue)",
                &[],
                None,
                None,
            ),
            (
                "Blake (Chapters 1900-1950)",
                "Blake (Chapters 1900-1950)",
                &[],
                None,
                None,
            ),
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
    fn a_number_told_beside_a_title_is_kept() {
        let name = Name::told("The Blake Omnibus", "Blake", "3");
        assert_eq!((name.kind, name.number.as_str()), (Kind::Volume, "3"));
        let name = Name::told("By Moonlight", "Blake", "3");
        assert_eq!(name.title, "By Moonlight");
        let name = Name::told("Blake", "Blake Omnibus", "2");
        assert_eq!((name.kind, name.number.as_str()), (Kind::Volume, "2"));
        let name = Name::told("Blake", "Blake (2019)", "3");
        assert_eq!((name.kind, name.number.as_str()), (Kind::Volume, "3"));
        for one in ["Blake", "Blake Omnibus", "Lantern, The"] {
            assert_eq!(Name::told(one, one, "1").kind, Kind::Other, "{one}");
        }
    }

    #[test]
    fn articles_do_not_count_in_the_order_of_titles() {
        let mut titles = [
            "Zed",
            "L’Orage",
            "The Lantern",
            "Blake 10",
            "A Tower",
            "Blake 2",
        ];
        titles.sort_by(|a, b| title_order(a, b));
        assert_eq!(
            titles,
            [
                "Blake 2",
                "Blake 10",
                "The Lantern",
                "L’Orage",
                "A Tower",
                "Zed"
            ]
        );
    }

    #[test]
    fn numbers_are_in_order() {
        let mut names = ["p10", "P2", "p1b", "p01", "cover", "p"];
        names.sort_by(|a, b| order(a, b));
        assert_eq!(names, ["cover", "p", "p01", "p1b", "P2", "p10"]);
    }
}
