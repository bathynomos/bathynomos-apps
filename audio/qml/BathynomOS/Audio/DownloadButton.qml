import QtQuick
import BathynomOS.Design
import BathynomOS.Kit
import BathynomOS.Audio

// The button of a page that copies what it shows from the server. The name under it
// tells the state, rather than what it does.
QtObject {
    id: root

    required property var browse
    // Said of all of it once it is here, in the gender of what it is.
    required property string downloaded
    //: Copies songs from the server, to listen to them without it.
    property string start: qsTr("Download")

    readonly property var button: ({
            spot: Browse.Download,
            touched: Touching.Download,
            icon: Icons.path(icon()),
            label: label(),
            progress: DownloadWords.going(browse.state) ? browse.progress ?? 0 : undefined
        })
    // What is in the way of it.
    readonly property string trouble: DownloadWords.stuck(browse.state) ? DownloadWords.progress(browse) : ""

    function icon(): string {
        switch (browse.state) {
        case undefined:
            return "download-simple";
        case "done":
            return "check";
        default:
            return "x";
        }
    }

    function label(): string {
        if (browse.state === undefined)
            return start;
        if (browse.state === "done")
            return downloaded;
        return DownloadWords.going(browse.state) ? DownloadWords.progress(browse) : qsTr("Cancel");
    }
}
