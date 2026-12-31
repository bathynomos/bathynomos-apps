import QtQuick
import BathynomOS.Design
import BathynomOS.Kit
import BathynomOS.Audio

// In place of the home when there is nothing to play.
Column {
    id: root

    required property Audio audio
    required property Metrics metrics

    readonly property var server: audio.server

    function help(): string {
        if (server.trouble !== undefined)
            return qsTr("You can also plug in a USB drive with your music or your audiobooks.");
        if (server.kind !== undefined)
            return qsTr("Your server has no music. You can also plug in a USB drive with your music or your audiobooks.");
        return qsTr("Plug in a USB drive with your music or your audiobooks, or link your Navidrome or Jellyfin server.");
    }

    spacing: metrics.space4

    PathShape {
        anchors.horizontalCenter: parent.horizontalCenter
        path: KitIcons.path("music-notes-fill")
        drawingSize: Icons.viewBoxSize
        size: root.metrics.emptyStateIcon
        color: Tokens.textTertiary
    }

    UiText {
        width: parent.width
        horizontalAlignment: Text.AlignHCenter
        wrapMode: Text.Wrap
        metrics: root.metrics
        textStyle: UiText.Title
        text: root.server.trouble !== undefined ? Words.trouble(root.server.trouble) : qsTr("There is nothing to listen to here yet.")
    }

    UiText {
        width: parent.width
        horizontalAlignment: Text.AlignHCenter
        wrapMode: Text.Wrap
        metrics: root.metrics
        color: Tokens.textSecondary
        text: root.help()
    }

    PillButton {
        id: button

        anchors.horizontalCenter: parent.horizontalCenter
        metrics: root.metrics
        focused: !root.audio.browse.inMenu || Touch.used

        Tap {
            id: tap

            onTapped: root.audio.touch(Touching.Button, 0, 0)
        }

        Veil {
            shown: tap.felt
            overWhite: button.focused
            radius: button.radius
        }

        text: {
            if (root.server.kind === undefined)
                return qsTr("Link a music server");
            return root.server.trouble === "refused" ? qsTr("Sign in") : qsTr("Try again");
        }
    }
}
