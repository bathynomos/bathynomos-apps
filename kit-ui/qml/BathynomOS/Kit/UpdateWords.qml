pragma Singleton

import QtQml
import BathynomOS.Kit

// What the settings say of the updates.
QtObject {
    function state(): string {
        return Updates.newer !== "" ? qsTr("New version") :
        //: %1 is the number of the version.
        qsTr("Version %1").arg(Updates.version);
    }

    // Under the state, which tells the version when there is no other.
    function details(): string {
        return Updates.newer === "" ? "" :
        //: %1 is the number of the version.
        qsTr("You have version %1.").arg(Updates.version);
    }
}
