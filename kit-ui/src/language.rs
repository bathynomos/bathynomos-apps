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
        #[rust_name = "written_language"]
        fn writtenLanguage(locale: &str) -> String;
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

/// Which of the languages `offered` is the first of those `preferred`, whatever the region:
/// one written in the same script, if a language has several.
pub fn choose(preferred: &[String], offered: &[&str]) -> Option<usize> {
    let written: Vec<_> = offered
        .iter()
        .map(|locale| ffi::written_language(locale))
        .collect();
    preferred.iter().find_map(|locale| {
        let wanted = ffi::written_language(locale);
        written.iter().position(|language| *language == wanted)
    })
}

/// Has the interface speak a language, with the application's own translation,
/// and in BathynomOS's typeface. To be called once Qt has started, before the window.
pub fn speak(language: &str, translation: &'static [u8]) {
    let known = TRANSLATIONS.iter().find(|(name, _)| *name == language);
    let (_, shared) = known.unwrap_or(&TRANSLATIONS[SOURCE]);
    ffi::install_translation(shared);
    ffi::install_translation(translation);
    ffi::install_typeface(TYPEFACE);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_language_offered_is_chosen_whatever_its_region() {
        const OFFERED: [&str; 5] = ["en", "fr", "pt", "zh_CN", "zh_TW"];
        for (preferred, chosen) in [
            (&["fr-CA", "en-US"][..], Some("fr")),
            (&["tlh", "fr"], Some("fr")),
            (&["tlh"], None),
            (&[], None),
            (&["pt-PT"], Some("pt")),
            (&["zh"], Some("zh_CN")),
            (&["zh-SG"], Some("zh_CN")),
            (&["zh-Hans-HK"], Some("zh_CN")),
            (&["zh-HK"], Some("zh_TW")),
            (&["zh-Hant"], Some("zh_TW")),
        ] {
            let tags: Vec<_> = preferred.iter().map(ToString::to_string).collect();
            let found = choose(&tags, &OFFERED).map(|place| OFFERED[place]);
            assert_eq!(found, chosen, "{preferred:?}");
        }
    }
}
