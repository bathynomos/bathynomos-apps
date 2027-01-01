//! How the view is told in which order the pages of the music are, and what they leave
//! out.

use bathynomos_kit_ui::described::{Describe, Described};
use cxx_qt::CxxQtType;

use super::audio::ffi::Audio;
use super::browse::tab;
use crate::looks::{Facet, Line, Look, Panel, Sheet, Sorting, Switch};

/// What it is sorted by (`sorting`), and what it is narrowed to: a `genre`, a `decade`, by
/// its first year, an `artist`, and whether to what is `listed`, was `neverPlayed` or was
/// `downloaded`.
pub(super) fn described_look(look: &Look) -> Described {
    let filter = &look.filter;
    let decade = filter.value(Facet::Decade);
    Described::default()
        .text("sorting", sorting(look.sorting))
        .text_if("genre", filter.genre.as_deref())
        .text_if("decade", decade.as_deref())
        .text_if("artist", filter.artist.as_deref())
        .with("listed", &filter.listed)
        .with("neverPlayed", &filter.never_played)
        .with("downloaded", &filter.downloaded)
}

impl Audio {
    /// What it is about (`sheet`: `sorting`, `filter`, `genre`, `decade` or `artist`), how
    /// many lines it has (`count`), and the one that has the `focus`. Empty while it is
    /// closed.
    pub fn panel(&self) -> Described {
        let browsing = &self.rust().stage.browsing;
        browsing.panel().map_or_else(Described::default, |panel| {
            let sheet = match panel.sheet() {
                Sheet::Sorting => "sorting",
                Sheet::Filter => "filter",
                Sheet::Values(it) => facet(it),
            };
            Described::default()
                .text("sheet", sheet)
                .with("tab", &tab(panel.tab()).repr)
                .number("count", panel.lines.all().len())
                .number("focus", panel.lines.focus())
        })
    }

    /// Its `kind` (`sorting`, `reversed`, `facet`, `any`, `value`, `switch` or `clear`) and
    /// its `name` among those; the `value` of a facet; whether it is the one that is
    /// chosen, or is on (`chosen`).
    pub fn panel_at(&self, index: i32) -> Described {
        let browsing = &self.rust().stage.browsing;
        let find = || {
            let panel = browsing.panel()?;
            let line = *panel.lines.all().get(usize::try_from(index).ok()?)?;
            Some((panel, line, browsing.looks().of(panel.tab())?))
        };
        find().map_or_else(Described::default, |(panel, line, look)| {
            described_line(panel, line, look)
        })
    }
}

fn described_line(panel: &Panel, line: Line, look: &Look) -> Described {
    let chosen = match panel.sheet() {
        Sheet::Values(facet) => look.filter.value(facet),
        Sheet::Sorting | Sheet::Filter => None,
    };
    let told = Described::default();
    match line {
        Line::Sorting(it) => told
            .text("kind", "sorting")
            .text("name", sorting(it))
            .with("chosen", &(it == look.sorting)),
        Line::Reversed => told
            .text("kind", "reversed")
            .with("chosen", &look.is_reversed),
        Line::Facet(it) => told
            .text("kind", "facet")
            .text("name", facet(it))
            .text_if("value", look.filter.value(it).as_deref()),
        Line::Any => told.text("kind", "any").with("chosen", &chosen.is_none()),
        Line::Value(place) => {
            let value = panel.value(place);
            told.text("kind", "value")
                .text_if("value", value)
                .with("chosen", &(value.is_some() && value == chosen.as_deref()))
        }
        Line::Switch(switch) => told
            .text("kind", "switch")
            .text(
                "name",
                match switch {
                    Switch::Listed => "listed",
                    Switch::NeverPlayed => "neverPlayed",
                    Switch::Downloaded => "downloaded",
                },
            )
            .with("chosen", &look.filter.is_on(switch)),
        Line::Clear => told.text("kind", "clear"),
    }
}

fn sorting(sorting: Sorting) -> &'static str {
    match sorting {
        Sorting::Name => "name",
        Sorting::Artist => "artist",
        Sorting::Added => "added",
        Sorting::Played => "played",
        Sorting::Plays => "plays",
        Sorting::Year => "year",
        Sorting::Albums => "albums",
    }
}

fn facet(facet: Facet) -> &'static str {
    match facet {
        Facet::Genre => "genre",
        Facet::Decade => "decade",
        Facet::Artist => "artist",
    }
}
