//! The keys of a [`LetterPad`], for QML to draw.

// The code that cxx-qt generates.
#![allow(unsafe_code)]

use bathynomos_kit::letter_pad::{COLUMNS, Key, LetterPad};

use crate::described::{Describe, Described, number};
use cxx_qt_lib::QString;

/// `Qt::Key_Backspace`.
const BACKSPACE: i32 = 0x0100_0003;

#[cxx_qt::bridge(namespace = "bathynomos::kit")]
mod ffi {
    // SAFETY: a type from cxx-qt-lib, declared with the header that defines
    // it.
    #[namespace = ""]
    unsafe extern "C++" {
        include!("cxx-qt-lib/qmap.h");
        type QMap_QString_QVariant = cxx_qt_lib::QMap<cxx_qt_lib::QMapPair_QString_QVariant>;
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
    }

    extern "RustQt" {
        /// The keys of a [`LetterPad`](super::LetterPad), which are always the same.
        #[qobject]
        #[qml_element]
        #[qml_singleton]
        #[qproperty(i32, count, READ, CONSTANT)]
        #[qproperty(i32, columns, READ, CONSTANT)]
        type LetterKeys = super::LetterKeysRust;

        /// Its `letter`, or whether it `erases`; the other one puts a space. It
        /// covers `span` columns from `column` on, in its `line`.
        #[qinvokable]
        fn at(self: &LetterKeys, key: i32) -> QMap_QString_QVariant;

        /// The text of a search once a real keyboard typed this, with a key as
        /// `Qt::Key` numbers it: the same when the key is not for a text.
        #[qinvokable]
        fn after(self: &LetterKeys, text: &QString, key: i32, typed: &QString) -> QString;
    }
}

pub struct LetterKeysRust {
    count: i32,
    columns: i32,
}

impl Default for LetterKeysRust {
    fn default() -> Self {
        Self {
            count: number(LetterPad::keys().count()),
            columns: number(COLUMNS),
        }
    }
}

impl ffi::LetterKeys {
    fn at(&self, key: i32) -> Described {
        usize::try_from(key).map(described).unwrap_or_default()
    }

    fn after(&self, text: &QString, key: i32, typed: &QString) -> QString {
        let mut pad = LetterPad::default();
        pad.fill(&text.to_string());
        if key == BACKSPACE {
            pad.erase();
        } else {
            pad.type_text(&typed.to_string());
        }
        QString::from(pad.text())
    }
}

fn described(key: usize) -> Described {
    let (column, line, span) = LetterPad::place(key);
    let described = Described::default()
        .number("column", column)
        .number("line", line)
        .number("span", span);
    match LetterPad::keys().nth(key) {
        Some(Key::Letter(letter)) => described.text("letter", &letter.to_string()),
        Some(Key::Erase) => described.with("erases", &true),
        Some(Key::Space) | None => described,
    }
}
