//! Builds the Qt side: the cxx and cxx-qt bridges, the C++ window with the
//! surface that libmpv draws on, and the `BathynomOS.Cinema` QML module.
//!
//! Qt is found through qmake: `QMAKE`, or `qmake6` or `qmake` on `PATH`; libmpv
//! through pkg-config.

use std::env;
use std::error::Error;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use bathynomos_linguist::Translation;
use cxx_qt_build::{CxxQtBuilder, QmlFile, QmlModule};
use winresource::WindowsResource;

fn main() -> Result<(), Box<dyn Error>> {
    forget_types_of_last_build()?;
    compile_translations()?;
    let module = QmlModule::new("BathynomOS.Cinema")
        .depend("QtQuick")
        .depend("QtQuick.Effects")
        .depend("QtQuick.Shapes")
        .depend("BathynomOS.Design")
        .depend("BathynomOS.Kit")
        .qml_files([
            "qml/BathynomOS/Cinema/Main.qml",
            "qml/BathynomOS/Cinema/BrowserView.qml",
            "qml/BathynomOS/Cinema/LinkView.qml",
            "qml/BathynomOS/Cinema/HomeView.qml",
            "qml/BathynomOS/Cinema/TitleView.qml",
            "qml/BathynomOS/Cinema/EpisodesView.qml",
            "qml/BathynomOS/Cinema/EpisodeCard.qml",
            "qml/BathynomOS/Cinema/EpisodePicture.qml",
            "qml/BathynomOS/Cinema/EpisodeRow.qml",
            "qml/BathynomOS/Cinema/DownloadButton.qml",
            "qml/BathynomOS/Cinema/QuitDialog.qml",
            "qml/BathynomOS/Cinema/EraseDialog.qml",
            "qml/BathynomOS/Cinema/RemovalDialog.qml",
            "qml/BathynomOS/Cinema/PlacesDialog.qml",
            "qml/BathynomOS/Cinema/DrivesDialog.qml",
            "qml/BathynomOS/Cinema/SeriesDownloadDialog.qml",
            "qml/BathynomOS/Cinema/OptionsView.qml",
            "qml/BathynomOS/Cinema/MarkingDialog.qml",
            "qml/BathynomOS/Cinema/HomeMenu.qml",
            "qml/BathynomOS/Cinema/Avatar.qml",
            "qml/BathynomOS/Cinema/SettingsView.qml",
            "qml/BathynomOS/Cinema/SettingValues.qml",
            "qml/BathynomOS/Cinema/SettingWords.qml",
            "qml/BathynomOS/Cinema/SearchView.qml",
            "qml/BathynomOS/Cinema/GuideView.qml",
            "qml/BathynomOS/Cinema/GuideLine.qml",
            "qml/BathynomOS/Cinema/ProgrammeInfo.qml",
            "qml/BathynomOS/Cinema/DialRow.qml",
            "qml/BathynomOS/Cinema/WatchingNow.qml",
            "qml/BathynomOS/Cinema/ChannelCard.qml",
            "qml/BathynomOS/Cinema/PosterCard.qml",
            "qml/BathynomOS/Cinema/PosterGrid.qml",
            "qml/BathynomOS/Cinema/DownloadsView.qml",
            "qml/BathynomOS/Cinema/Shade.qml",
            "qml/BathynomOS/Cinema/StartedCard.qml",
            "qml/BathynomOS/Cinema/ScrubPreview.qml",
            "qml/BathynomOS/Cinema/SearchPlace.qml",
            "qml/BathynomOS/Cinema/SkipSign.qml",
            "qml/BathynomOS/Cinema/OfferView.qml",
            "qml/BathynomOS/Cinema/PlayerView.qml",
            "qml/BathynomOS/Cinema/Controls.qml",
            "qml/BathynomOS/Cinema/ActionButton.qml",
            "qml/BathynomOS/Cinema/TrackList.qml",
            "qml/BathynomOS/Cinema/TrackRow.qml",
            "qml/BathynomOS/Cinema/Hints.qml",
            "qml/BathynomOS/Cinema/SeekBar.qml",
            "qml/BathynomOS/Cinema/Thumbnail.qml",
            "qml/BathynomOS/Cinema/ThumbnailStrip.qml",
        ])
        .qml_file(QmlFile::from("qml/BathynomOS/Cinema/TitleWords.qml").singleton(true))
        .qml_file(QmlFile::from("qml/BathynomOS/Cinema/WatchWords.qml").singleton(true));
    let system = env::var("CARGO_CFG_TARGET_OS")?;
    // It also tells the linker where libmpv is, which `libmpv2-sys` does not.
    let mpv = pkg_config::probe_library("mpv")?;
    let builder = CxxQtBuilder::new_qml_module(module);
    let builder = mpv
        .include_paths
        .iter()
        .fold(builder, CxxQtBuilder::include_dir);
    builder
        // Only the directory of the headers: cxx-qt-build watches it for changes, and
        // writes `.qmlls.ini` at the root, so the second build would start over.
        .crate_include_root(Some("cpp".to_owned()))
        .qt_module("Quick")
        .qt_module("OpenGL")
        .files([
            "src/bridge/browser.rs",
            "src/bridge/linker.rs",
            "src/bridge/picture_in_picture.rs",
            "src/bridge/player.rs",
            "src/bridge/window.rs",
        ])
        .cpp_file("cpp/window.h")
        .cpp_file("cpp/window.cpp")
        .cpp_file("cpp/redraw.h")
        .cpp_file("cpp/video_surface.h")
        .cpp_file("cpp/video_surface.cpp")
        .cpp_file(if system == "android" {
            "cpp/picture_in_picture_android.cpp"
        } else {
            "cpp/picture_in_picture.cpp"
        })
        .build();
    println!("cargo:rerun-if-changed=qml");
    if system == "windows" {
        // What Windows shows of the program.
        WindowsResource::new()
            .set_icon("packaging/windows/bathynomos-cinema.ico")
            .set("ProductName", "Cinema")
            .set("FileDescription", "Cinema")
            .compile_for("bathynomos-cinema")?;
    }
    Ok(())
}

/// Compiles the translations, and lists the languages of the interface for
/// `src/language.rs`, each with its translation and the names it has for all
/// the languages, from <https://github.com/unicode-org/cldr-json>.
fn compile_translations() -> Result<(), Box<dyn Error>> {
    let out = PathBuf::from(env::var("OUT_DIR")?);
    let root = PathBuf::from(env::var("CARGO_MANIFEST_DIR")?);
    let list: String = bathynomos_linguist::compile(Path::new(""), &out)?
        .iter()
        .map(|Translation { locale, file }| {
            let names = root.join(format!("assets/cldr/{locale}.json"));
            format!(
                "Interface {{ language: {locale:?}, translation: include_bytes!({file:?}), \
                 names: include_bytes!({names:?}) }},\n"
            )
        })
        .collect();
    std::fs::write(
        out.join("interfaces.rs"),
        format!("static INTERFACES: &[Interface] = &[\n{list}];\n"),
    )?;
    Ok(())
}

/// Removes the description of the module's types that the last build left.
///
/// cxx-qt-build 0.10 runs `qmlcachegen` before it writes this file, so a later
/// build would compile the QML with the types of the build before.
fn forget_types_of_last_build() -> Result<(), Box<dyn Error>> {
    let modules = PathBuf::from(env::var("OUT_DIR")?).join("qt-build-utils/qml_modules");
    match std::fs::remove_file(modules.join("BathynomOS/Cinema/plugin.qmltypes")) {
        Err(error) if error.kind() != ErrorKind::NotFound => Err(error.into()),
        _ => Ok(()),
    }
}
