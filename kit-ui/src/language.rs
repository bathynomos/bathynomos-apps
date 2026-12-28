//! The language and the typeface of an interface.

#![allow(unsafe_code)]

#[cxx::bridge(namespace = "bathynomos::kit")]
mod ffi {
    // SAFETY: declared with the header that defines them; the last two give the
    // application a translator and a typeface, whose data lasts as long as the
    // program.
    unsafe extern "C++" {
        include!("bathynomos-kit-ui/language.h");

        /// Those that the system prefers, the first the best, as BCP 47 writes
        /// them.
        fn languages() -> Vec<String>;
        #[rust_name = "install_translation"]
        fn installTranslation(translation: &'static [u8]);
        #[rust_name = "install_typeface"]
        fn installTypeface(typeface: &'static [u8]);
    }
}

pub use ffi::languages;

// `TRANSLATIONS`, those of `BathynomOS.Kit`, and `SOURCE`, that of its source text.
include!(concat!(env!("OUT_DIR"), "/translations.rs"));

/// The one that `BathynomOS.Design` names, and leaves to each program to bring.
const TYPEFACE: &[u8] = include_bytes!("../assets/manrope/Manrope.ttf");

/// Has the interface speak a language, with the application's own translation,
/// and in BathynomOS's typeface. To be called once Qt has started, before the window.
pub fn speak(language: &str, translation: &'static [u8]) {
    let known = TRANSLATIONS.iter().find(|(name, _)| *name == language);
    let (_, shared) = known.unwrap_or(&TRANSLATIONS[SOURCE]);
    ffi::install_translation(shared);
    ffi::install_translation(translation);
    ffi::install_typeface(TYPEFACE);
}
