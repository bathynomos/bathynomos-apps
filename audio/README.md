<div align="center">

# Audio

**Your audiobooks, your podcasts and your music, on a television or in your hands.**

[Download](../README.md#download) · [What is new](../changelog/en.md)

<p><img src="docs/images/player.jpg" width="860" alt="A song playing, beside the cover of its album: the buttons to pause, skip, shuffle and repeat, and the queue"></p>

</div>

Audio plays the audiobooks and the songs on a USB drive, the music of your [Navidrome](https://www.navidrome.org) and [Jellyfin](https://jellyfin.org) servers, and the audiobooks of [Audiobookshelf](https://www.audiobookshelf.org). It runs on Android and Linux.

- **Plug in a drive and listen.** Albums are put together from what is written in the files, or from their names. FLAC, MP3, M4A, Ogg, Opus and WAV files play, among others.
- **Books that wait for you.** Each audiobook starts again where you stopped, at the speed you chose for it, with its chapters. With Audiobookshelf, that is where you stopped on any device.
- **Podcasts,** found by their names or added by their addresses, straight from those who make them.
- **To fall asleep.** A timer lowers the sound and stops, after some minutes or at the end of the chapter.
- **Your servers too,** as many as you have, with their playlists, and one search for everything.
- **No gap between the songs** of an album.
- **The words of a song,** line after line, when it comes with them.
- **Away from home.** Download an album, a book or an episode, and listen without a connection.
- **On a phone,** it goes on while the screen is off, and stops for a call.
- **A controller or a finger.** Either is enough for everything.

<p><img src="docs/images/album.jpg" alt="The page of an album: its cover, a button to listen to it, and its songs"></p>

## Files on a drive

Songs without tags are sorted by their directories and names. The words of a song, and the cover of an album, can be beside the songs:

```
Artist/Album/01 Title.flac
Artist/Album/01 Title.lrc
Artist/Album/cover.jpg
```

An M4B file is an audiobook, and so is what is in a directory named `Audiobooks`, or what has “Audiobook” for a genre. A book can be one file, or several in a directory:

```
Audiobooks/Author/Title.m4b
Audiobooks/Author/Title/01 Chapter.mp3
```

The cover shown is [credited here](docs/images/README.md). Audio comes without books or songs, and is not affiliated with Navidrome, Jellyfin or Audiobookshelf.
