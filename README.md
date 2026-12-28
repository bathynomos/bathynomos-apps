<div align="center">

# BathynomOS apps

**Cinema, Reader and Music: your films, your books and your songs, on a television or in your hands.**

[Cinema](docs/cinema.md) · [Reader](reader/README.md) · [Music](music/README.md) · [Download](#download) · [What is new](changelog/en.md)

<p><a href="docs/cinema.md"><img src="docs/images/home.jpg" width="860" alt="The home screen of Cinema: the film Spring over a picture from it, and a row of posters below"></a></p>

</div>

They play what you already have, on a USB drive or on a server at home. A controller, a remote or a finger is enough for everything.

They are made for [BathynomOS](https://github.com/bathynomos/bathynomos), which turns a PC into a game console, and also run without it.

<table>
<tr>
<td width="50%"><a href="reader/README.md"><img src="reader/docs/images/series.jpg" alt="The page of a series in Reader: its cover, and those of its volumes"></a></td>
<td width="50%"><a href="music/README.md"><img src="music/docs/images/player.jpg" alt="A song playing in Music, beside the cover of its album"></a></td>
</tr>
<tr>
<td valign="top"><b><a href="reader/README.md">Reader</a>,</b> for comics, manga, webtoons and novels.</td>
<td valign="top"><b><a href="music/README.md">Music</a>,</b> for albums and playlists.</td>
</tr>
</table>

## Download

| | Android | Windows | Linux |
|---|---|---|---|
| **Cinema** | [APK](https://github.com/bathynomos/bathynomos-apps/releases/latest/download/bathynomos-cinema-android.apk) | [Installer](https://github.com/bathynomos/bathynomos-apps/releases/latest/download/bathynomos-cinema-x86_64-setup.exe) | [AppImage](https://github.com/bathynomos/bathynomos-apps/releases/latest/download/bathynomos-cinema-x86_64.AppImage) |
| **Reader** | [APK](https://github.com/bathynomos/bathynomos-apps/releases/latest/download/bathynomos-reader-android.apk) | | [AppImage](https://github.com/bathynomos/bathynomos-apps/releases/latest/download/bathynomos-reader-x86_64.AppImage), [64-bit ARM](https://github.com/bathynomos/bathynomos-apps/releases/latest/download/bathynomos-reader-aarch64.AppImage) |
| **Music** | [APK](https://github.com/bathynomos/bathynomos-apps/releases/latest/download/bathynomos-music-android.apk) | | [AppImage](https://github.com/bathynomos/bathynomos-apps/releases/latest/download/bathynomos-music-x86_64.AppImage) |

Reader also has a [file for a jailbroken Kindle](https://github.com/bathynomos/bathynomos-apps/releases/latest/download/bathynomos-reader-kindle.zip) with a touch screen ([how to install it](packaging/kindle/README.md)).

> [!NOTE]
> These are early versions: some things may not work as they should on your device. If so, [tell us](https://github.com/bathynomos/bathynomos-apps/issues).

Android 9 or later, on a phone, a tablet or a television. On Linux, a system as recent as Ubuntu 24.04. The interface is in English and French. The next version adds fifteen languages, translated by machine: corrections are welcome.

## Build

It needs Rust, Qt 6.8 with its Linguist tools, libclang, and the development files of libmpv, FFmpeg, OpenGL and libudev. The tests also run the `ffmpeg` command.

```sh
cargo run                                   # Cinema
cargo run -- film.mkv                       # Cinema, to play one film
cargo build -p bathynomos-reader-pdf        # the program that draws PDF files for Reader
cargo run -p bathynomos-reader              # Reader
cargo run -p bathynomos-reader -- comics    # Reader, with a directory in the place of the drives
cargo run -p bathynomos-music               # Music
```

To build a package, follow the instructions for [Linux](packaging/linux/README.md), [Windows](packaging/windows/README.md), [Android](packaging/android/README.md) or a [Kindle](packaging/kindle/README.md). Before changing the code, read the [working rules](AGENTS.md).

## Licence

The apps are free software under the [GPL-3.0-or-later](LICENSE). Third-party parts keep their own licences, recorded in [REUSE.toml](REUSE.toml). The works in the pictures are free, and credited for [Cinema](docs/images/README.md), [Reader](reader/docs/images/README.md) and [Music](music/docs/images/README.md).

They come without films, books or music, and are not affiliated with the media servers they connect to.
