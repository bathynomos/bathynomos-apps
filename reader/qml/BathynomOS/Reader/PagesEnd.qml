import QtQuick
import BathynomOS.Design
import BathynomOS.Kit
import BathynomOS.Reader

// What comes after the last page.
Item {
    id: root

    required property Reader reader
    required property WindowMetrics metrics
    required property bool shown
    required property bool covered

    readonly property var view: reader.reading
    readonly property bool hasNext: view.next !== undefined

    opacity: shown ? 1 : 0
    visible: opacity > 0
    enabled: shown

    Behavior on opacity {
        NumberAnimation {
            duration: Tokens.durationSlow
        }
    }

    Bleed {
        Rectangle {
            anchors.fill: parent
            color: Qt.alpha(Tokens.bgBase, 0.94)

            // Back to the last page.
            Tap {
                gesturePolicy: TapHandler.ReleaseWithinBounds
                onTapped: root.reader.comeBack()
            }
        }
    }

    Column {
        anchors.centerIn: parent
        spacing: root.metrics.space5

        UiText {
            anchors.horizontalCenter: parent.horizontalCenter
            metrics: root.metrics
            textStyle: UiText.Title
            //: %1 is a book: "Volume 3".
            text: root.view.book ? qsTr("End of “%1”").arg(Words.shortly(root.view.book.name)) : ""
        }

        CoverCard {
            anchors.horizontalCenter: parent.horizontalCenter
            visible: root.hasNext
            width: 300 * root.metrics.unit
            metrics: root.metrics
            card: root.view.next ?? ({})
            focused: false
            gesturePolicy: TapHandler.ReleaseWithinBounds
            title: Words.book(card.name)
            onChosen: root.reader.choose(0, 0)
        }

        Row {
            anchors.horizontalCenter: parent.horizontalCenter
            spacing: root.metrics.space3

            PillButton {
                id: readOn

                visible: root.hasNext
                metrics: root.metrics
                focused: !root.covered && !Touch.used
                text: qsTr("Read on")

                Tap {
                    id: readOnTap

                    gesturePolicy: TapHandler.ReleaseWithinBounds
                    onTapped: root.reader.choose(0, 0)
                }

                Veil {
                    shown: readOnTap.felt
                    radius: readOn.radius
                }
            }

            PillButton {
                id: closing

                metrics: root.metrics
                focused: !root.hasNext && !root.covered && !Touch.used
                text: qsTr("Close the book")

                Tap {
                    id: closeTap

                    gesturePolicy: TapHandler.ReleaseWithinBounds
                    onTapped: root.reader.choose(0, 1)
                }

                Veil {
                    shown: closeTap.felt
                    radius: closing.radius
                }
            }
        }
    }

    Hints {
        reader: root.reader
        metrics: root.metrics
        hints: {
            const close = {
                button: HintBar.Back,
                label: qsTr("Close the book")
            };
            const next = {
                button: HintBar.Accept,
                label: qsTr("Read on")
            };
            return root.hasNext ? [close, next] : [close];
        }
    }
}
