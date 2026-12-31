pragma Singleton

import QtQuick

// What several pages say of an album, of a playlist, and of the server.
QtObject {
    function title(album: var): string {
        if (album.title !== undefined)
            return album.title;
        //: Songs that belong to no album.
        return album.count > 0 ? qsTr("Other songs") : "";
    }

    function playlist(playlist: var): string {
        if (playlist.title !== undefined)
            return playlist.title;
        //: The songs that the listener added to their list.
        return playlist.count > 0 ? qsTr("My list") : "";
    }

    function songs(count: int): string {
        return count > 0 ? qsTr("%n song(s)", "", count) : "";
    }

    function albums(count: int): string {
        //: How many albums an artist has.
        return count > 0 ? qsTr("%n album(s)", "", count) : "";
    }

    function artist(album: var): string {
        if (album.artist !== undefined)
            return album.artist;
        return album.title !== undefined && album.several ? qsTr("Various artists") : "";
    }

    // In a few words.
    function length(seconds: real): string {
        const minutes = Math.max(1, Math.round(seconds / 60));
        const hours = Math.floor(minutes / 60);
        if (hours === 0)
            //: How long an album is, in minutes.
            return qsTr("%1 min").arg(minutes);
        //: How long an album is, in hours and minutes.
        return qsTr("%1 h %2").arg(hours).arg(String(minutes % 60).padStart(2, "0"));
    }

    // Who made it, when, and how long it is.
    function about(album: var): string {
        if (album.count === undefined)
            return "";
        // A line does not end between a number and what it counts, nor start by a dot.
        const counts = [songs(album.count), length(album.length)].map(count => count.replace(/ /g, "\u00a0"));
        return [artist(album), album.year, ...counts].filter(Boolean).join("\u00a0· ");
    }

    // What there is to say of an album or of a book.
    function facts(work: var): string {
        return work.book ? place(work) : about(work);
    }

    // The same in a few words, beside a cover.
    function brief(work: var): string {
        const left = work.left !== undefined ? this.left(work.left).replace(/ /g, "\u00a0") : "";
        return [artist(work), left].filter(Boolean).join("\u00a0· ");
    }

    // Who wrote a book, and how long it is.
    function book(book: var): string {
        return [book.artist, length(book.length ?? 0).replace(/ /g, "\u00a0")].filter(Boolean).join("\u00a0· ");
    }

    // Who wrote it, and where the listener is in it.
    function place(work: var): string {
        if (work.left === undefined)
            return book(work);
        return [work.artist, chapter(work.chapter), left(work.left)].filter(Boolean).join(" · ");
    }

    function chapter(number: int): string {
        //: A chapter of a book, by its number.
        return qsTr("Chapter %1").arg(number);
    }

    // Goes on with an album or a book.
    function resume(work: var): string {
        if (work.chapter === undefined)
            return qsTr("Resume");
        //: %1 is "Chapter 9".
        return qsTr("Resume %1").arg(chapter(work.chapter));
    }

    function left(seconds: real): string {
        //: What is left to listen to: %1 is "8 h 12" or "12 min".
        return qsTr("%1 left").arg(length(seconds));
    }

    // What is left before a timer ends.
    function wait(seconds: real): string {
        return qsTr("%1 min").arg(Math.max(1, Math.ceil(seconds / 60)));
    }

    function speed(speed: real): string {
        //: How fast a book is read: "1.5×".
        return qsTr("%1×").arg(speed.toLocaleString(Qt.locale(), "f", speed % 1 === 0 ? 0 : speed * 2 % 1 === 0 ? 1 : 2));
    }

    // When a book stops by itself: after some minutes, at the end of the chapter for zero,
    // and never for -1.
    function timer(minutes: int): string {
        if (minutes < 0)
            //: The timer that stops a book is not set.
            return qsTr("Off");
        if (minutes === 0)
            return qsTr("End of the chapter");
        //: How long a timer is, in hours.
        return minutes % 60 === 0 ? qsTr("%1 h").arg(minutes / 60) : qsTr("%1 min").arg(minutes);
    }

    // Why the server that is linked does not give its music.
    function trouble(trouble: string): string {
        switch (trouble) {
        case "untrusted":
            return qsTr("The certificate of this server cannot be trusted.");
        case "starting":
            return qsTr("The server is starting. Try again in a moment.");
        case "no-server":
            return qsTr("There is no music server at this address.");
        case "refused":
            return qsTr("The music server asks you to sign in again.");
        case "forbidden":
        case "no-tokens":
            return qsTr("The server doesn't let applications in with this account.");
        case "failed":
            return qsTr("Something went wrong on the server. Try again.");
        default:
            return qsTr("The music server isn't answering.");
        }
    }
}
