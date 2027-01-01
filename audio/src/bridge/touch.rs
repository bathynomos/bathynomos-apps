//! What a finger does.

use std::pin::Pin;

use bathynomos_controller::buttons::Button;
use bathynomos_design::text_entry::{Input, TouchPhase, char_index};
use bathynomos_kit_ui::keyboard::retype;
use cxx_qt::CxxQtType;
use cxx_qt_lib::QString;

use super::audio::ffi::{self, Audio};
use crate::browsing::{self, Action, BookAction, PodcastAction, Section, Setting, Spot, Tab, Tool};
use crate::playing::{self, Choice, Control, Face, Way};
use crate::stage::Target;

fn page(section: i32) -> Option<Section> {
    let section = ffi::Section { repr: section };
    match section {
        ffi::Section::Home => Some(Section::Home),
        ffi::Section::Books => Some(Section::Books),
        ffi::Section::Podcasts => Some(Section::Podcasts),
        ffi::Section::Music => Some(Section::Music),
        ffi::Section::Downloads => Some(Section::Downloads),
        ffi::Section::Search => Some(Section::Search),
        ffi::Section::Settings => Some(Section::Settings),
        _ => None,
    }
}

pub(super) fn tab(tab: i32) -> Option<Tab> {
    match (ffi::Tab { repr: tab }) {
        ffi::Tab::Albums => Some(Tab::Albums),
        ffi::Tab::Artists => Some(Tab::Artists),
        ffi::Tab::Songs => Some(Tab::Songs),
        ffi::Tab::Genres => Some(Tab::Genres),
        ffi::Tab::Playlists => Some(Tab::Playlists),
        _ => None,
    }
}

fn tool(tool: i32) -> Option<Tool> {
    match (ffi::Tool { repr: tool }) {
        ffi::Tool::Sort => Some(Tool::Sort),
        ffi::Tool::Filter => Some(Tool::Filter),
        ffi::Tool::Mix => Some(Tool::Shuffle),
        _ => None,
    }
}

fn setting(setting: i32, server: Option<usize>) -> Option<Setting> {
    match (ffi::Setting { repr: setting }) {
        ffi::Setting::Server => server.map(Setting::Server),
        ffi::Setting::SignOut => server.map(Setting::SignOut),
        ffi::Setting::AnotherServer => Some(Setting::AnotherServer),
        ffi::Setting::Drives => Some(Setting::Drives),
        ffi::Setting::MobileData => Some(Setting::MobileData),
        ffi::Setting::History => Some(Setting::History),
        ffi::Setting::EraseHistory => Some(Setting::EraseHistory),
        ffi::Setting::Updates => Some(Setting::Updates),
        _ => None,
    }
}

fn control(focus: i32) -> Option<playing::Target> {
    let focus = ffi::Focus { repr: focus };
    Some(match focus {
        ffi::Focus::List => playing::Target::List,
        ffi::Focus::Shuffle => playing::Target::Control(Control::Shuffle),
        ffi::Focus::ToPrevious => playing::Target::Control(Control::Previous),
        ffi::Focus::Play => playing::Target::Control(Control::Play),
        ffi::Focus::ToNext => playing::Target::Control(Control::Next),
        ffi::Focus::Repeat => playing::Target::Control(Control::Repeat),
        ffi::Focus::ToWords => playing::Target::Way(Way::To(Face::Words)),
        ffi::Focus::ToQueue => playing::Target::Way(Way::To(Face::Queue)),
        ffi::Focus::ToChapters => playing::Target::Way(Way::To(Face::Chapters)),
        ffi::Focus::ToSpeed => playing::Target::Way(Way::Choose(Choice::Speed)),
        ffi::Focus::ToTimer => playing::Target::Way(Way::Choose(Choice::Timer)),
        _ => return None,
    })
}

/// `at` is the page, the control or the place of what is touched, or its row, and
/// `column` its place there.
fn target(touched: ffi::Touched, at: i32, column: i32) -> Option<Target> {
    use browsing::Target as Browsed;
    use playing::Target as Played;

    let place = usize::try_from(at);
    let column = usize::try_from(column);
    Some(match touched {
        ffi::Touched::Page => Target::Browsing(Browsed::Entry(page(at)?)),
        ffi::Touched::Tab => Target::Browsing(Browsed::Tab(tab(at)?)),
        ffi::Touched::Tool => Target::Browsing(Browsed::Tool(tool(at)?)),
        ffi::Touched::Card => Target::Browsing(Browsed::Card {
            row: place.ok()?,
            column: column.ok()?,
        }),
        ffi::Touched::Cell => Target::Browsing(Browsed::Cell(place.ok()?)),
        ffi::Touched::Listen => Target::Browsing(Browsed::Spot(Spot::Action(Action::Listen))),
        ffi::Touched::Mix => Target::Browsing(Browsed::Spot(Spot::Action(Action::Shuffle))),
        ffi::Touched::Download => Target::Browsing(Browsed::Spot(Spot::Action(Action::Download))),
        ffi::Touched::More => Target::Browsing(Browsed::Spot(Spot::Action(Action::More))),
        ffi::Touched::Restart => Target::Browsing(Browsed::BookAction(BookAction::Restart)),
        ffi::Touched::Mark => Target::Browsing(Browsed::BookAction(BookAction::Mark)),
        ffi::Touched::Leave => Target::Browsing(Browsed::PodcastAction(PodcastAction::Leave)),
        ffi::Touched::Song => Target::Browsing(Browsed::Spot(Spot::Song(place.ok()?))),
        ffi::Touched::Letter => Target::Browsing(Browsed::Key(place.ok()?)),
        ffi::Touched::Hit => Target::Browsing(Browsed::Found {
            row: place.ok()?,
            column: column.ok()?,
        }),
        ffi::Touched::Choice => Target::Browsing(Browsed::Choice(place.ok()?)),
        ffi::Touched::Kept | ffi::Touched::KeptAction => Target::Browsing(Browsed::Kept {
            place: place.ok()?,
            on_action: touched == ffi::Touched::KeptAction,
        }),
        ffi::Touched::Button => Target::Browsing(Browsed::Button),
        ffi::Touched::Setting => Target::Browsing(Browsed::Setting(setting(at, column.ok())?)),
        ffi::Touched::Control => Target::Playing(control(at)?),
        ffi::Touched::Value => Target::Playing(Played::Value(place.ok()?)),
        ffi::Touched::Chapter => Target::Playing(Played::Chapter(place.ok()?)),
        ffi::Touched::Line => Target::Playing(Played::Line(place.ok()?)),
        ffi::Touched::Upcoming => Target::Playing(Played::Upcoming(place.ok()?)),
        ffi::Touched::Removal => Target::Playing(Played::Removal(place.ok()?)),
        ffi::Touched::Answer => Target::Answer(place.ok()?),
        _ => return None,
    })
}

impl Audio {
    pub fn touch(self: Pin<&mut Self>, touched: ffi::Touched, at: i32, column: i32) {
        self.touch_with(target(touched, at, column), Button::Confirm);
    }

    pub fn hold(self: Pin<&mut Self>, touched: ffi::Touched, at: i32, column: i32) {
        self.touch_with(target(touched, at, column), Button::Menu);
    }

    fn touch_with(mut self: Pin<&mut Self>, target: Option<Target>, button: Button) {
        if let Some(target) = target {
            self.as_mut().rust_mut().stage.touch(target, button);
            self.show_after(true);
        }
    }

    pub fn go_back(mut self: Pin<&mut Self>) {
        self.as_mut().rust_mut().stage.press(Button::Back);
        self.show_after(true);
    }

    /// The gesture of the system: from the home, it leaves the music in the background.
    pub fn go_back_or_hide(mut self: Pin<&mut Self>) {
        if self.as_mut().rust_mut().stage.go_back() {
            self.show_after(true);
        } else {
            self.hidden();
        }
    }

    pub fn go_to_player(mut self: Pin<&mut Self>) {
        self.as_mut().rust_mut().stage.go_to_player();
        self.show_after(true);
    }

    pub fn toggle(mut self: Pin<&mut Self>) {
        self.as_mut().rust_mut().stage.toggle();
        self.show_after(true);
    }

    pub fn skip(mut self: Pin<&mut Self>) {
        self.as_mut().rust_mut().stage.skip();
        self.show_after(true);
    }

    pub fn resume(mut self: Pin<&mut Self>) {
        self.as_mut().rust_mut().stage.resume();
        self.show_after(true);
    }

    pub fn quit(mut self: Pin<&mut Self>) {
        self.as_mut().rust_mut().stage.ask_to_quit();
        self.show_after(true);
    }

    pub fn slide(mut self: Pin<&mut Self>, part: f64, has_left: bool) {
        self.as_mut().rust_mut().stage.slide(part, has_left);
        self.show_after(true);
    }

    pub fn cancel_slide(mut self: Pin<&mut Self>) {
        self.as_mut().rust_mut().stage.cancel_slide();
        self.show_after(true);
    }

    pub fn touch_keyboard(self: Pin<&mut Self>, finger: i32, phase: i32, x: f64, y: f64) {
        self.type_in(Input::Touch {
            finger,
            phase: TouchPhase { repr: phase }.into(),
            x,
            y,
        });
    }

    pub fn place_caret(self: Pin<&mut Self>, position: i32) {
        if let Some(linking) = self.rust().stage.linking() {
            let index = char_index(&linking.entry().text(), position);
            self.type_in(Input::PlaceCaret(index));
        }
    }

    pub fn retype(mut self: Pin<&mut Self>, text: &QString) {
        let Some(linking) = self.rust().stage.linking() else {
            return;
        };
        for input in retype(linking.entry(), &text.to_string()) {
            self.as_mut().rust_mut().stage.type_in(input);
        }
        self.show_after(true);
    }

    pub fn look_for(mut self: Pin<&mut Self>, text: &QString) {
        self.as_mut()
            .rust_mut()
            .stage
            .browsing
            .look_for(&text.to_string());
        self.show_after(true);
    }

    pub fn accept_typing(self: Pin<&mut Self>) {
        self.type_in(Input::Done);
    }

    pub fn cancel_typing(self: Pin<&mut Self>) {
        self.type_in(Input::Cancel);
    }

    fn type_in(mut self: Pin<&mut Self>, input: Input) {
        self.as_mut().rust_mut().stage.type_in(input);
        self.show_after(true);
    }
}
