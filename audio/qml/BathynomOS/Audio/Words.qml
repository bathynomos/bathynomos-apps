pragma Singleton

import QtQuick

// What several pages say of an album, of a playlist, of a podcast, and of the server.
QtObject {
    function title(album: var): string {
        if (album.title !== undefined)
            return album.title;
        //: Songs that belong to no album.
        return album.count > 0 ? qsTr("Other songs") : "";
    }

    // What a page of the music is sorted by.
    function sorting(name: string): string {
        switch (name) {
        case "artist":
            return qsTr("Artist");
        case "added":
            return qsTr("Recently added");
        case "played":
            return qsTr("Recently played");
        case "plays":
            return qsTr("Most played");
        case "year":
            return qsTr("Year");
        case "albums":
            //: What the genres are sorted by.
            return qsTr("Number of albums");
        default:
            //: What the albums are sorted by: in alphabetical order.
            return qsTr("Name");
        }
    }

    // What a page shows alone.
    function narrowing(name: string): string {
        switch (name) {
        case "listed":
            return qsTr("My list");
        case "neverPlayed":
            //: Albums or songs that the listener never played.
            return qsTr("Never played");
        default:
            return qsTr("Downloaded");
        }
    }

    function decade(year: string): string {
        //: Ten years, by the first of them: "1990s".
        return qsTr("%1s").arg(year);
    }

    // All that a page is narrowed to; empty for nothing.
    function filter(look: var): string {
        const decades = look.decade !== undefined ? decade(look.decade) : "";
        const switches = ["listed", "neverPlayed", "downloaded"].filter(name => look[name]).map(narrowing);
        return [look.genre, decades, look.artist, ...switches].filter(Boolean).join(", ");
    }

    // What stands in place of the cover of something that can be listened to.
    function icon(work: var): string {
        if (work.podcast || work.episode)
            return "microphone-fill";
        return work.book ? "book-open-fill" : "music-notes-fill";
    }

    function playlist(playlist: var): string {
        if (playlist.title !== undefined)
            return playlist.title;
        //: The songs that the listener added to their list.
        return playlist.count > 0 ? qsTr("My list") : "";
    }

    // A day, in seconds since 1970.
    function day(seconds: real): string {
        const date = new Date(seconds * 1000);
        const today = new Date();
        const days = Math.round((new Date(today).setHours(0, 0, 0, 0) - new Date(date).setHours(0, 0, 0, 0)) / 86400000);
        if (days === 0)
            return qsTr("Today");
        if (days === 1)
            return qsTr("Yesterday");
        //: How a day is written, without its year: "December 24".
        const near = qsTr("MMMM d");
        //: The same with its year: "December 24, 2025".
        const far = qsTr("MMMM d, yyyy");
        return Qt.locale().toString(date, days > 0 && days < 300 ? near : far);
    }

    function episodes(count: int): string {
        //: How many episodes a podcast has.
        return count > 0 ? qsTr("%n episode(s)", "", count) : "";
    }

    // Those that the listener has not heard yet.
    function unheard(podcast: var): string {
        //: Under a podcast: how many new episodes it has.
        return podcast.unheard > 0 ? qsTr("%n new", "", podcast.unheard) : "";
    }

    // When an episode came out, and what is left of it.
    function aired(episode: var): string {
        const time = episode.left !== undefined ? left(episode.left) : episode.length > 0 ? length(episode.length) : "";
        const parts = [episode.published !== undefined ? day(episode.published) : "", time];
        return parts.filter(Boolean).map(part => part.replace(/ /g, "\u00a0")).join("\u00a0· ");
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

    // What there is to say of what can be listened to.
    function facts(work: var): string {
        if (work.adds)
            return qsTr("By its name, or by the address of its feed.");
        if (work.podcast)
            return [work.artist, episodes(work.count)].filter(Boolean).join(" · ");
        if (work.episode)
            return [work.artist, aired(work)].filter(Boolean).join(" · ");
        return work.book ? place(work) : about(work);
    }

    // The same in a few words, beside a cover.
    function brief(work: var): string {
        if (work.adds || work.podcast)
            return facts(work);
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

    // Goes on with an album, a book or an episode.
    function resume(work: var): string {
        if (work.chapter === undefined || work.episode)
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

    // Why the server that is linked gives nothing.
    function trouble(trouble: string): string {
        switch (trouble) {
        case "untrusted":
            return qsTr("The certificate of this server cannot be trusted.");
        case "starting":
            return qsTr("The server is starting. Try again in a moment.");
        case "no-server":
            return qsTr("There is no server of music or audiobooks at this address.");
        case "refused":
            return qsTr("The server asks you to sign in again.");
        case "forbidden":
        case "no-tokens":
            return qsTr("The server doesn't let applications in with this account.");
        case "failed":
            return qsTr("Something went wrong on the server. Try again.");
        default:
            return qsTr("The server isn't answering.");
        }
    }
}
