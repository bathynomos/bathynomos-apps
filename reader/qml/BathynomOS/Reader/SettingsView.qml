import QtQuick
import BathynomOS.Kit
import BathynomOS.Reader

SettingsPage {
    id: root

    required property Reader reader
    // A dialog or the menu has the focus.
    required property bool covered

    readonly property var view: reader.settings

    place: view.focus ?? 0
    focusShown: !covered && !Touch.used
    onChosen: index => reader.choose(index, 0)
    onQuitChosen: reader.quit()

    // In the order in which Reader has them.
    lines: {
        const lines = [
            {
                //: Those that have the comics and the novels of the reader.
                label: qsTr("Servers"),
                details: qsTr("Komga, Kavita, Jellyfin or OPDS, on a computer of your home or elsewhere. Several can be linked."),
                value: view.servers.length > 0 ? view.servers.join(", ") :
                //: No server is linked yet.
                qsTr("Link")
            },
            {
                label: qsTr("Two pages side by side"),
                details: qsTr("When the screen is wide enough. Each series can be read otherwise: open the options while you read."),
                on: view.pairs === true
            }
        ];
        if (view.drives >= 0)
            lines.push({
                label: qsTr("USB drives"),
                details: qsTr("The system decides whether Reader can show the books of a drive."),
                value: view.mayReadDrives ?
                //: Whether the application may read the USB drives.
                qsTr("Allowed") :
                //: Whether the application may read the USB drives.
                qsTr("Not allowed")
            });
        if (view.mobileData >= 0)
            lines.push({
                //: Whether the downloads may use it.
                label: qsTr("Downloads on mobile data"),
                value: view.usesMobileData ?
                //: Whether the downloads may use mobile data.
                qsTr("Allowed", "downloads") :
                //: Whether the downloads may use mobile data.
                qsTr("Not allowed", "downloads")
            });
        if (view.updates >= 0)
            lines.push({
                //: The newer versions of the application.
                label: qsTr("Updates"),
                details: UpdateWords.details(),
                value: UpdateWords.state()
            });
        if (view.history >= 0)
            lines.push({
            label: qsTr("Keep my history"),
            on: view.keepsHistory === true
        }, {
            label: qsTr("Erase history")
        });
        return lines;
    }
}
