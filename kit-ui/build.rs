//! Builds the `BathynomOS.Kit` QML module with the C++ of the crate, and exports
//! them to the applications.
//!
//! Qt is found through qmake: `QMAKE`, or `qmake6` or `qmake` on `PATH`.

use std::env;
use std::error::Error;

use cxx_qt_build::{CxxQtBuilder, QmlFile, QmlModule};

fn main() -> Result<(), Box<dyn Error>> {
    bathynomos_qt_build::forget_types_of_last_build("BathynomOS.Kit")?;
    bathynomos_qt_build::compile_translations()?;
    println!("cargo:rerun-if-changed=qml");
    let module = QmlModule::new("BathynomOS.Kit")
        .depend("QtQuick")
        .depend("QtQuick.Effects")
        .depend("BathynomOS.Design")
        .qml_file(QmlFile::from("qml/BathynomOS/Kit/DownloadWords.qml").singleton(true))
        .qml_file(QmlFile::from("qml/BathynomOS/Kit/KeyWords.qml").singleton(true))
        .qml_file(QmlFile::from("qml/BathynomOS/Kit/Sliding.qml").singleton(true))
        .qml_file(QmlFile::from("qml/BathynomOS/Kit/UpdateWords.qml").singleton(true))
        .qml_file("qml/BathynomOS/Kit/ActionDisc.qml")
        .qml_file("qml/BathynomOS/Kit/ActionPill.qml")
        .qml_file("qml/BathynomOS/Kit/ActionStack.qml")
        .qml_file("qml/BathynomOS/Kit/AskingPage.qml")
        .qml_file("qml/BathynomOS/Kit/Backdrop.qml")
        .qml_file("qml/BathynomOS/Kit/BackButton.qml")
        .qml_file("qml/BathynomOS/Kit/Bleed.qml")
        .qml_file("qml/BathynomOS/Kit/Card.qml")
        .qml_file("qml/BathynomOS/Kit/Badge.qml")
        .qml_file("qml/BathynomOS/Kit/CaptionedCard.qml")
        .qml_file("qml/BathynomOS/Kit/CardGrid.qml")
        .qml_file("qml/BathynomOS/Kit/CardPicture.qml")
        .qml_file("qml/BathynomOS/Kit/Rounded.qml")
        .qml_file("qml/BathynomOS/Kit/CardRow.qml")
        .qml_file("qml/BathynomOS/Kit/CardWords.qml")
        .qml_file("qml/BathynomOS/Kit/CoverPicture.qml")
        .qml_file("qml/BathynomOS/Kit/DownloadList.qml")
        .qml_file("qml/BathynomOS/Kit/Fading.qml")
        .qml_file("qml/BathynomOS/Kit/FocusList.qml")
        .qml_file("qml/BathynomOS/Kit/Glide.qml")
        .qml_file("qml/BathynomOS/Kit/ItemAbout.qml")
        .qml_file("qml/BathynomOS/Kit/ItemInfo.qml")
        .qml_file("qml/BathynomOS/Kit/ItemName.qml")
        .qml_file("qml/BathynomOS/Kit/ItemPage.qml")
        .qml_file("qml/BathynomOS/Kit/LetterPad.qml")
        .qml_file("qml/BathynomOS/Kit/Menu.qml")
        .qml_file("qml/BathynomOS/Kit/MenuEntry.qml")
        .qml_file("qml/BathynomOS/Kit/MenuPage.qml")
        .qml_file("qml/BathynomOS/Kit/Navigation.qml")
        .qml_file("qml/BathynomOS/Kit/OptionsPanel.qml")
        .qml_file("qml/BathynomOS/Kit/PageGrid.qml")
        .qml_file("qml/BathynomOS/Kit/PageTitle.qml")
        .qml_file("qml/BathynomOS/Kit/Passage.qml")
        .qml_file("qml/BathynomOS/Kit/ProgressLine.qml")
        .qml_file("qml/BathynomOS/Kit/ProgressRing.qml")
        .qml_file("qml/BathynomOS/Kit/QuestionDialog.qml")
        .qml_file("qml/BathynomOS/Kit/QuitButton.qml")
        .qml_file("qml/BathynomOS/Kit/RowHeading.qml")
        .qml_file("qml/BathynomOS/Kit/RowsPage.qml")
        .qml_file("qml/BathynomOS/Kit/Scene.qml")
        .qml_file("qml/BathynomOS/Kit/SearchPage.qml")
        .qml_file("qml/BathynomOS/Kit/ServerList.qml")
        .qml_file("qml/BathynomOS/Kit/SettingRow.qml")
        .qml_file("qml/BathynomOS/Kit/SettingsPage.qml")
        .qml_file("qml/BathynomOS/Kit/SidePanel.qml")
        .qml_file("qml/BathynomOS/Kit/Stretch.qml")
        .qml_file("qml/BathynomOS/Kit/SystemField.qml")
        .qml_file("qml/BathynomOS/Kit/Tap.qml")
        .qml_file("qml/BathynomOS/Kit/TopShade.qml")
        .qml_file("qml/BathynomOS/Kit/TypingView.qml")
        .qml_file("qml/BathynomOS/Kit/Veil.qml")
        .qml_file("qml/BathynomOS/Kit/Waiting.qml")
        .qml_file("qml/BathynomOS/Kit/UpdateNotice.qml")
        .qml_file("qml/BathynomOS/Kit/UpdatesDialog.qml")
        .qml_file("qml/BathynomOS/Kit/WindowMetrics.qml");
    let builder = CxxQtBuilder::new_qml_module(module);
    let builder = match env::var("CARGO_CFG_TARGET_OS")?.as_str() {
        "android" => builder
            .file("src/android.rs")
            .file("src/measure.rs")
            .cpp_file("cpp/awake_android.cpp")
            .cpp_file("cpp/drives_android.cpp")
            .cpp_file("cpp/measure_android.cpp")
            .cpp_file("cpp/stage_android.cpp")
            .cpp_file("cpp/transfers_android.cpp")
            .cpp_file("cpp/updates_android.cpp"),
        "windows" => builder
            .cpp_file("cpp/awake_windows.cpp")
            .cpp_file("cpp/stage.cpp"),
        _ => builder
            .qt_module("DBus")
            .cpp_file("cpp/awake_linux.cpp")
            .cpp_file("cpp/stage.cpp"),
    };
    builder
        // Only the directory of the headers: cxx-qt-build watches it for changes, and
        // writes `.qmlls.ini` at the root, so the second build would start over.
        .crate_include_root(Some("cpp".to_owned()))
        .qt_module("Quick")
        .file("src/fling.rs")
        .file("src/icons.rs")
        .file("src/language.rs")
        .file("src/letter_pad.rs")
        .file("src/pictures.rs")
        .file("src/safe_area.rs")
        .file("src/touch.rs")
        .file("src/updates.rs")
        .cpp_file("cpp/awake.cpp")
        .cpp_file("cpp/language.cpp")
        .cpp_file("cpp/memory.cpp")
        .cpp_file("cpp/pictures.cpp")
        .cpp_file("cpp/touch.cpp")
        .build()
        .export_include_prefixes(["bathynomos-kit-ui"])
        .export();
    Ok(())
}
