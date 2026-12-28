import QtQuick
import BathynomOS.Cinema
import BathynomOS.Design
import BathynomOS.Kit

// Asks whether the application may read the drive that was plugged in.
QuestionDialog {
    id: root

    required property Browser browser

    metrics: WindowMetrics {
        viewWidth: root.width
        viewHeight: root.height
    }
    shown: browser.asksForDrives
    title: qsTr("Show the videos of this USB drive?")
    details: qsTr("Then allow Cinema to access files, in the settings that open.")
    answers: [qsTr("Not now"),
        //: Lets the application read the drive.
        qsTr("Allow")]
    focusIndex: browser.drivesAgreed ? 1 : 0
    onTapped: answer => browser.touch(Browse.Answer, 0, answer)
}
