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

    readonly property string cover: audio.song.cover ?? ""
    // Of a book that has several.
    readonly property var chapter: audio.reading.chapters > 1 ? audio.reading.chapter : undefined

    // A finger stops the song there, in an upright window.
    width: metrics.upright ? parent.width : 514 * metrics.unit
    height: (metrics.upright ? 128 : 80) * metrics.unit
    radius: metrics.radiusMedium
    color: Tokens.bgElevated

    Tap {
        id: tap

        gesturePolicy: TapHandler.ReleaseWithinBounds
        onTapped: root.audio.goToPlayer()
    }

    Rounded {
        anchors.fill: parent
        radius: root.radius

        Backdrop {
            anchors.fill: parent
            visible: root.cover !== ""
            cover: root.cover
            veil: 0.72
            shaded: false
        }

        ProgressBar {
            anchors.bottom: parent.bottom
            width: parent.width
            height: root.metrics.space1
            radius: 0
            audio: root.audio
        }
    }

    Veil {
        shown: tap.felt
        radius: root.radius
    }

    CardPicture {
        id: picture

        x: root.metrics.space3
        y: (parent.height - height) / 2
        width: (root.metrics.upright ? 96 : 56) * root.metrics.unit
        height: width
        radius: root.metrics.radiusSmall
        metrics: root.metrics
        address: root.cover

        NoCover {
            icon: Words.icon(root.audio.song)
            visible: picture.address === "" || picture.status === Image.Error
        }
    }

    Column {
        anchors.left: picture.right
        anchors.leftMargin: root.metrics.space3
        anchors.right: glyph.visible ? glyph.left : buttons.left
        anchors.rightMargin: root.metrics.space3
        anchors.verticalCenter: parent.verticalCenter

        UiText {
            width: parent.width
            metrics: root.metrics
            textStyle: UiText.Label
            elide: Text.ElideRight
            text: root.chapter === undefined ? root.audio.song.title ?? "" : Words.chapter(root.chapter)
        }

        UiText {
            width: parent.width
            visible: text !== ""
            metrics: root.metrics
            textStyle: UiText.Caption
            color: Tokens.textSecondary
            elide: Text.ElideRight
            text: (root.chapter === undefined ? root.audio.song.artist : root.audio.song.title) ?? ""
        }
    }

    Row {
        id: buttons

        anchors.right: parent.right
        anchors.rightMargin: root.metrics.space2
        anchors.verticalCenter: parent.verticalCenter

        ToggleButton {
            audio: root.audio
            metrics: root.metrics
        }

        RoundButton {
            visible: Touch.used
            metrics: root.metrics
            icon: KitIcons.path("skip-forward")
            focused: false
            held: !root.audio.canSkip
            // What is under it is not touched.
            alone: true
            onChosen: root.audio.skip()
        }
    }

    ButtonGlyph {
        id: glyph

        anchors.right: parent.right
        anchors.rightMargin: root.metrics.space3
        anchors.verticalCenter: parent.verticalCenter
        visible: !Touch.used
        name: ControllerGlyphs.glyph(Controller.TopButton, root.audio.buttonLabels)
        size: root.metrics.glyphSize
        color: Tokens.textPrimary
    }
}
