import QtQuick
import BathynomOS.Design
import BathynomOS.Kit
import BathynomOS.Audio

// A chapter of a book.
RowFrame {
    id: root

    // As `described` of `src/bridge/listening.rs` tells it.
    required property var chapter
    // The listener is in it.
    required property bool current

    signal chosen

    leadingWidth: metrics.iconRow
    textHeight: name.height

    Tap {
        id: tap

        onTapped: root.chosen()
    }

    Veil {
        shown: tap.felt
        radius: root.radius
    }

    Icon {
        anchors.left: parent.left
        anchors.leftMargin: root.metrics.rowPadding
        anchors.verticalCenter: parent.verticalCenter
        visible: root.current
        name: "speaker-high"
        size: root.metrics.iconRow
        asynchronous: true
        color: Tokens.textPrimary
    }

    UiText {
        anchors.left: parent.left
        anchors.leftMargin: root.metrics.rowPadding
        anchors.verticalCenter: parent.verticalCenter
        visible: !root.current
        metrics: root.metrics
        color: Tokens.textTertiary
        text: root.chapter.number ?? ""
    }

    UiText {
        id: name

        anchors.left: parent.left
        anchors.leftMargin: root.contentX
        anchors.right: length.left
        anchors.rightMargin: root.metrics.space4
        anchors.verticalCenter: parent.verticalCenter
        metrics: root.metrics
        elide: Text.ElideRight
        text: root.chapter.title ?? (root.chapter.number ? Words.chapter(root.chapter.number) : "")
    }

    UiText {
        id: length

        anchors.right: parent.right
        anchors.rightMargin: root.metrics.rowPadding
        anchors.verticalCenter: parent.verticalCenter
        metrics: root.metrics
        textStyle: UiText.Label
        color: Tokens.textSecondary
        text: root.chapter.length > 0 ? Clock.time(root.chapter.length) : ""
        font.features: ({
                "tnum": 1
            })
    }
}
