pragma Singleton

import QtQuick
import BathynomOS.Design

// What is said of a copy from the server, or of several as one: its `state`, the part
// of it that is here (`progress`), and its `size` in bytes once it is known.
QtObject {
    // It is on its way.
    function going(state: var): bool {
        return ["waiting", "wifi", "copying"].includes(state);
    }

    // It cannot be had.
    function stuck(state: var): bool {
        return ["no-room", "refused", "gone", "failed"].includes(state);
    }

    // Path data, for what the confirm button does with a copy in this state.
    function icon(state: var): string {
        if (state === undefined)
            return Icons.path("download-simple");
        return Icons.path(state === "done" ? "trash" : "x");
    }

    function size(bytes: real): string {
        return Qt.locale().formattedDataSize(bytes, 1, Locale.DataSizeSIFormat);
    }

    // Empty when there is none.
    function progress(copy: var): string {
        switch (copy.state) {
        case undefined:
            return "";
        case "copying":
            //: How much is downloaded.
            return qsTr("%1%").arg(Math.floor(copy.progress * 100));
        case "done":
            return copy.size !== undefined ? size(copy.size) : "";
        case "no-room":
            //: Said of a download.
            return qsTr("Not enough space");
        case "wifi":
            //: Said of a download that does not use mobile data.
            return qsTr("Waiting for Wi-Fi");
        case "refused":
            //: Said of a download that the server does not let this account have.
            return qsTr("Not allowed by your server");
        case "gone":
            //: Said of a download that the server has no more.
            return qsTr("No longer available");
        case "failed":
            //: Said of a download that cannot be had.
            return qsTr("Not downloaded");
        default:
            //: Said of a download that has not started.
            return qsTr("Waiting");
        }
    }
}
