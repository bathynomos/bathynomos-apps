import QtQuick
import BathynomOS.Audio

// A song as `listedAt` tells it.
SongRow {
    required property var song

    cover: song.cover ?? ""
    title: song.title ?? ""
    about: [song.artist, song.album].filter(Boolean).join(" · ")
    length: song.length ?? 0
    playing: song.playing === true
    downloaded: song.downloaded === true
}
