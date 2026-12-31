import QtQuick
import BathynomOS.Design
import BathynomOS.Kit
import BathynomOS.Audio

// What plays, at the bottom of what there is to play, and the button that goes
// there.
Rectangle {
    id: root

    required property Audio audio
    required property WindowMetrics metrics

    // A finger stops the song there, in an upright window.
    width: metrics.upright ? parent.width : 514 * metrics.unit
    height: (metrics.upright ? 104 : 80) * metrics.unit
    radius: metrics.radiusMedium
    color: Tokens.bgElevated

    Tap {
        id: tap

        gesturePolicy: TapHandler.ReleaseWithinBounds
        onTapped: root.audio.goToPlayer()
    }

    Veil {
        shown: tap.felt
        radius: root.radius
    }

    CardPicture {
        id: cover

        x: root.metrics.space3
        anchors.verticalCenter: parent.verticalCenter
        width: (root.metrics.upright ? 72 : 56) * root.metrics.unit
        height: width
        radius: root.metrics.radiusSmall
        metrics: root.metrics
        address: root.audio.song.cover ?? ""

        NoCover {
            visible: cover.address === "" || cover.status === Image.Error
        }
    }

    UiText {
        anchors.left: cover.right
        anchors.leftMargin: root.metrics.space3
        anchors.right: glyph.visible ? glyph.left : toggle.left
        anchors.rightMargin: root.metrics.space3
        anchors.verticalCenter: parent.verticalCenter
        metrics: root.metrics
        textStyle: UiText.Label
        elide: Text.ElideRight
        text: {
            const title = root.audio.song.title ?? "";
            const chapter = root.audio.reading.chapter;
            return chapter === undefined ? title : `${title} · ${Words.chapter(chapter)}`;
        }
    }

    ToggleButton {
        id: toggle

        anchors.right: parent.right
        anchors.rightMargin: root.metrics.space2
        anchors.verticalCenter: parent.verticalCenter
        implicitWidth: visible ? root.height : 0
        implicitHeight: root.height
        audio: root.audio
        metrics: root.metrics
    }

    ButtonGlyph {
        id: glyph

        anchors.right: toggle.left
        anchors.rightMargin: root.metrics.space3
        anchors.verticalCenter: parent.verticalCenter
        visible: !Touch.used
        name: ControllerGlyphs.glyph(Controller.TopButton, root.audio.buttonLabels)
        size: root.metrics.glyphSize
        color: Tokens.textPrimary
    }

    ProgressBar {
        anchors.left: cover.right
        anchors.leftMargin: root.metrics.space3
        anchors.right: glyph.visible ? glyph.left : toggle.left
        anchors.rightMargin: root.metrics.space3
        anchors.bottom: parent.bottom
        anchors.bottomMargin: root.metrics.space2
        height: root.metrics.space1
        audio: root.audio
    }
}
