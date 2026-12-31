import QtQuick
import BathynomOS.Cinema
import BathynomOS.Kit

// Asks whether what was watched is to be forgotten.
QuestionDialog {
    required property Browser browser

    shown: browser.erasing
    title: qsTr("Erase history?")
    details: ""
    answers: [qsTr("Cancel"), qsTr("Erase")]
    focusIndex: browser.eraseAgreed ? 1 : 0
    onTapped: answer => browser.touch(Browse.Answer, 0, answer)
}
