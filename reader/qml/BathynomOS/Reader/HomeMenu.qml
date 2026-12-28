import QtQuick
import BathynomOS.Design
import BathynomOS.Kit
import BathynomOS.Reader

// The settings, the search, the home and the categories.
Menu {
    id: root

    required property Reader reader
    // A dialog has the focus.
    required property bool covered

    readonly property var view: reader.menu

    function page(place: int): var {
        const top = reader.homeTopAt(place);
        switch (top.kind) {
        case "home":
            return {
                place: place,
                icon: "house",
                name: qsTr("Home")
            };
        case "downloads":
            return {
                place: place,
                icon: "download-simple",
                name: qsTr("Downloaded")
            };
        case "drives":
            return {
                place: place,
                icon: "usb",
                //: All the comics of a drive that is plugged in.
                name: qsTr("USB drive")
            };
        default:
            return {
                place: place,
                icon: "books",
                name: top.name ?? ""
            };
        }
    }

    settings: 0
    search: 1
    focusedPlace: covered || Touch.used ? -1 : view.focus
    openPlace: view.current
    onChosen: place => reader.chooseTop(place)
    // After the settings and the search.
    pages: reader.homeEdition, Array.from({
        length: view.count - 2
    }, (_, index) => page(index + 2))
}
