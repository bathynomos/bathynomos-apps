import QtQuick
import BathynomOS.Design
import BathynomOS.Kit
import BathynomOS.Cinema

// Downloads an episode, or tells how far its download is.
Rectangle {
    id: root

    // As Browser.episodeDownload() describes it.
    required property var download
    required property bool focused
    property bool touched: false
    required property Metrics metrics

    readonly property bool pending: download.state !== undefined && download.state !== "done"
    readonly property bool stuck: DownloadWords.stuck(download.state)

    implicitWidth: 72 * metrics.unit
    implicitHeight: implicitWidth
    radius: height / 2
    transform: Lift {
        target: root
        focused: root.focused
    }
    color: focused ? Tokens.focusFill : Tokens.bgElevated

    Veil {
        shown: root.touched
        radius: root.radius
    }

    Icon {
        anchors.centerIn: parent
        // Under the focus, what the button does; or else what there is.
        name: {
            if (root.download.state === undefined)
                return "download-simple";
            if (root.focused)
                return root.pending ? "x" : "trash";
            if (root.stuck)
                return "warning";
            // A finger has no focus to tell that it stops the download.
            if (root.pending)
                return Touch.used ? "x" : "download-simple";
            return "check";
        }
        size: 34 * root.metrics.unit
        asynchronous: true
        color: root.focused ? Tokens.textOnFocus : Tokens.textPrimary
    }

    ProgressRing {
        anchors.fill: parent
        visible: root.pending && !root.stuck
        metrics: root.metrics
        progress: root.download.progress ?? 0
        lit: root.focused
    }
}
