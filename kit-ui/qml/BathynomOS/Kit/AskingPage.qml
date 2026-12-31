import QtQuick
import BathynomOS.Design
import BathynomOS.Kit

// Asks for what a server needs: its "address", then the "name" and the "password" of
// an account there, "their-name" for someone who is invited, the "server-name"
// that it is to be given, its second address, "away" from home, or
// the name or the address of a "podcast".
TypingView {
    id: root

    required property string question
    // The kind of the server that was found: "Komga".
    property string server: ""
    // Its people sign in with their email address.
    property bool byMail: false
    // Whose password it is, when it is known.
    property string whose: ""
    // Addresses to take after.
    property string examples: ""
    // Something else answers at this address.
    property string noServer: ""
    // Why what was typed did not do: "unreachable", "untrusted", "starting",
    // "no-server", "another-server", "too-old", "refused", "forbidden", "no-tokens" or "failed".
    property string wrong: ""

    title: {
        switch (question) {
        case "address":
            return qsTr("What is the address of your server?");
        case "name":
            return qsTr("What is the name of your account?");
        case "their-name":
            return qsTr("What is the name of their account?");
        case "password":
            //: %1 is the name of an account.
            return whose !== "" ? qsTr("What is the password of %1?").arg(whose) : qsTr("What is the password?");
        case "server-name":
            return qsTr("What do you want to call this server?");
        case "podcast":
            return qsTr("Which podcast do you want to add?");
        case "away":
            return qsTr("What is the address of this server away from home?");
        default:
            return "";
        }
    }
    help: {
        if (question === "address")
            return examples;
        if (question === "podcast")
            return qsTr("Its name, or the address of its feed.");
        if (question === "away")
            return qsTr("The one it has on Tailscale, for example. Leave it empty if there is none.");
        if (question !== "name" || server === "")
            return "";
        if (byMail)
            //: %1 is the kind of the server: "Komga".
            return qsTr("On %1, it is an email address.").arg(server);
        //: %1 is the kind of the server: "Kavita".
        return qsTr("The one you use on %1.").arg(server);
    }
    trouble: {
        switch (wrong) {
        case "":
            return "";
        case "unreachable":
            return qsTr("Nothing answers at this address.");
        case "untrusted":
            return qsTr("The certificate of this server cannot be trusted.");
        case "starting":
            return qsTr("The server is starting. Try again in a moment.");
        case "no-server":
            return noServer;
        case "another-server":
            return qsTr("The server at this address doesn't know your account.");
        case "too-old":
            return qsTr("This server is too old. Its owner can update it.");
        case "refused":
            return qsTr("The name or the password is wrong.");
        case "forbidden":
        case "no-tokens":
            return qsTr("The server doesn't let applications in with this account.");
        default:
            return qsTr("Something went wrong on the server. Try again.");
        }
    }
    pending: qsTr("Connecting…")
    hints: {
        if (question === "address" || question === "away")
            return Qt.ImhUrlCharactersOnly;
        return byMail && question === "name" ? Qt.ImhEmailCharactersOnly : Qt.ImhNone;
    }
}
