pragma ComponentBehavior: Bound

import QtQuick
import BathynomOS.Design
import BathynomOS.Kit

// The letters on the left, and what is found on the right. In an upright window, the
// letters are at the bottom, under the thumb. A finger uses the keyboard of the
// system where it has one, and what it types is over what is found.
Item {
    id: root

    required property WindowMetrics metrics
    // What the menu takes at the bottom, and the hints over it in an upright window.
    required property real footHeight
    required property real hintsRoom
    // What was typed.
    required property string text
    // The letters have the focus, and which of them has it or gets it back.
    required property bool typing
    required property int key
    // What can be looked for.
    required property string placeholder
    // Another page is over this one.
    required property bool held
    // The text is of what is found now, and nothing is.
    required property bool nothing
    // What is found before anything is typed, if one word says it.
    property string offered: ""

    readonly property bool headed: heading.visible
    readonly property alias lettersWidth: letters.width

    // Under the letters.
    property alias below: letters.data
    default property alias found: place.data

    signal retyped(string text)
    signal tapped(key: int)

    // The most of it: under the first touch, the letters do not follow the hints
    // that go away.
    property real hintsKept: 0
    onHintsRoomChanged: hintsKept = Math.max(hintsKept, hintsRoom)
    Component.onCompleted: {
        hintsKept = hintsRoom;
        // What was found stays in sight on the way back from a page.
        if (text === "")
            field.item?.open();
    }

    readonly property real head: (metrics.upright ? 154 : 140) * metrics.unit
    readonly property bool lettersUnder: metrics.upright && !Touch.typesOnSystem

    Column {
        id: letters

        x: root.metrics.marginX
        y: root.lettersUnder ? root.height - root.footHeight - root.hintsKept - height - spacing : 140 * root.metrics.unit
        width: root.metrics.upright ? root.width - 2 * x : 504 * root.metrics.unit
        spacing: 16 * root.metrics.unit

        Loader {
            id: field

            width: parent.width
            active: Touch.typesOnSystem
            visible: active
            sourceComponent: SystemField {
                metrics: root.metrics
                text: root.text
                title: placeholder
                placeholder: root.placeholder
                inputMethodHints: Qt.ImhNoAutoUppercase
                enterKey: Qt.EnterKeySearch
                held: root.held
                onEdited: text => root.retyped(text)
                onAccepted: Qt.inputMethod.hide()
            }
        }

        LetterPad {
            visible: !Touch.typesOnSystem
            width: parent.width
            metrics: root.metrics
            focused: root.typing
            key: root.key
            onTapped: key => root.tapped(key)
        }
    }

    Row {
        id: heading

        x: place.x + root.metrics.marginX
        y: root.head + (root.metrics.upright && Touch.typesOnSystem ? letters.height + letters.spacing : 0)
        height: 46 * root.metrics.unit
        spacing: 4 * root.metrics.unit
        visible: root.text === "" ? root.offered !== "" : !Touch.typesOnSystem

        UiText {
            anchors.verticalCenter: parent.verticalCenter
            text: root.text || root.offered
            metrics: root.metrics
            textStyle: UiText.Heading
        }

        // Where the next letter goes.
        Rectangle {
            anchors.verticalCenter: parent.verticalCenter
            visible: root.text !== ""
            width: 4 * root.metrics.unit
            height: parent.height
            color: Tokens.textPrimary
        }
    }

    UiText {
        x: heading.x
        y: place.y + root.metrics.space5
        visible: root.nothing
        text: qsTr("Nothing matches.")
        color: Tokens.textSecondary
        metrics: root.metrics
    }

    Item {
        id: place

        x: root.metrics.upright ? 0 : 664 * root.metrics.unit - root.metrics.marginX
        width: root.width - x
        anchors.top: heading.visible ? heading.bottom : heading.top
        anchors.bottom: root.lettersUnder ? letters.top : parent.bottom
        anchors.bottomMargin: root.lettersUnder ? 0 : root.footHeight + root.hintsRoom
    }
}
