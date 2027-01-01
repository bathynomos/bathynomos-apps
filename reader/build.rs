//! Builds the Qt side: the cxx and cxx-qt bridges, the C++ window and the
//! `BathynomOS.Reader` QML module.
//!
//! Qt is found through qmake: `QMAKE`, or `qmake6` or `qmake` on `PATH`.

use std::error::Error;
use std::fs;

use cxx_qt_build::{CxxQtBuilder, QmlFile, QmlModule};

fn main() -> Result<(), Box<dyn Error>> {
    bathynomos_qt_build::forget_types_of_last_build("BathynomOS.Reader")?;
    bathynomos_qt_build::compile_translations()?;
    println!("cargo:rerun-if-changed=qml");
    let mut module = QmlModule::new("BathynomOS.Reader")
        .depend("QtQuick")
        .depend("QtQuick.Effects")
        .depend("BathynomOS.Design")
        .depend("BathynomOS.Kit");
    for entry in fs::read_dir("qml/BathynomOS/Reader")? {
        let path = entry?.path();
        let is_singleton = fs::read_to_string(&path)?.starts_with("pragma Singleton");
        module = module.qml_file(QmlFile::from(path).singleton(is_singleton));
    }
    let mut pictures = Vec::new();
    for entry in fs::read_dir("trial")? {
        let path = entry?.path();
        if path.extension().is_some_and(|it| it == "jpg") {
            pictures.push(path);
        }
    }
    CxxQtBuilder::new_qml_module(module)
        .qrc_resources(pictures)
        // Only the directory of the headers: cxx-qt-build watches it for changes, and
        // writes `.qmlls.ini` at the root, so the second build would start over.
        .crate_include_root(Some("cpp".to_owned()))
        .qt_module("Quick")
        .files([
            "src/bridge/reader.rs",
            "src/bridge/window.rs",
        ])
        .cpp_file("cpp/window.h")
        .cpp_file("cpp/window.cpp")
        .build();
    Ok(())
}
