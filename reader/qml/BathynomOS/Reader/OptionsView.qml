import QtQuick
import BathynomOS.Design
import BathynomOS.Kit
import BathynomOS.Reader

// What can be done with the book that has the focus, or with a server.
OptionsPanel {
    id: root

    required property Reader reader

    function ofBook(book: var): var {
        return {
            name: Words.shortly(book.name),
            details: book.series,
            cover: book.cover,
            lines: [book.finished ? {
                    icon: KitIcons.path("arrow-counter-clockwise"),
                    label: qsTr("Mark as unread")
                } : {
                    icon: Icons.path("check"),
                    label: qsTr("Mark as read")
                }, ...(reader.series.copies === undefined ? [] : copies(book.copy))]
        };
    }

    // What can be done with the copy of a book.
    function copies(copy: var): var {
        const cancel = {
            icon: Icons.path("x"),
            label: qsTr("Cancel the download")
        };
        switch (copy) {
        case undefined:
            return [
                {
                    icon: Icons.path("download-simple"),
                    //: Copies a book from its server.
                    label: qsTr("Download")
                }
            ];
        case "whole":
            return [
                {
                    icon: Icons.path("trash"),
                    label: qsTr("Remove the download")
                }
            ];
        case "failed":
            return [cancel,
                {
                    icon: Icons.path("arrow-clockwise"),
                    //: After the download of a book failed.
                    label: qsTr("Try again")
                }
            ];
        default:
            return [cancel];
        }
    }

    function ofServer(server: var): var {
        return {
            name: server.name,
            details: server.site,
            lines: [
                {
                    icon: Icons.path("pencil-simple"),
                    //: Gives a server another name.
                    label: qsTr("Rename")
                },
                {
                    icon: Icons.path("user"),
                    label: server.standing === "refused" ? qsTr("Sign in again") : qsTr("Change account")
                },
                ...(server.hasTwoSides ? [
                        {
                            icon: Icons.path("globe"),
                            //: The second address of a server, for when the reader is not at home.
                            label: qsTr("Address away from home")
                        }
                    ] : []),
                {
                    icon: KitIcons.path("sign-out"),
                    label: qsTr("Sign out")
                }
            ]
        };
    }

    buttonLabels: reader.buttonLabels
    confirmsRight: reader.confirmsRight
    about: {
        switch (reader.over) {
        case Reading.OfBook:
            return reader.edition, ofBook(reader.bookAt(reader.series.focus));
        case Reading.OfServer:
            return ofServer(reader.servers.chosen);
        default:
            return undefined;
        }
    }
    focusIndex: reader.overFocus
    coverShape: 1.42
    onChosen: index => reader.choose(0, index)
    onClosed: reader.goBack()

    Connections {
        target: root.reader
        enabled: root.shown

        function onNudged(direction) {
            root.nudge(direction);
        }
    }
}
