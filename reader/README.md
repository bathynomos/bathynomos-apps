<div align="center">

# Reader

**Your comics, manga, webtoons and novels, on a television or in your hands.**

[Download](../README.md#download) · [What is new](../changelog/en.md)

<p><img src="docs/images/pages.jpg" width="860" alt="Two pages of the comic Little Nemo in Slumberland side by side, over the whole screen"></p>

</div>

Reader opens the books on a USB drive, and the library of a [Komga](https://komga.org), [Kavita](https://www.kavitareader.com) or [Jellyfin](https://jellyfin.org) server, or of any other with an [OPDS](https://opds.io) catalogue. It reads CBZ, CBR, PDF and EPUB files, and runs on Android and Linux. Its core also reads the books of [BathynomOS Paper](https://github.com/bathynomos/bathynomos-paper).

- **Plug in a drive and read.** Series and volumes are recognised from their file names, with no server or network.
- **All your servers together,** with one search. Your page follows you between your devices, except on an OPDS catalogue, which cannot keep it.
- **On a train too.** Download a book or a series, read it without a connection, and the server learns your page when it is back.
- **Each kind as it is meant to be read.** One page or two side by side, or a page across the whole width, from left to right or from right to left, or one long strip, remembered for each series.
- **Close enough to read.** Enlarge a page with the triggers, and the next button goes from one part of it to the next.
- **A controller or a finger.** Either is enough for everything.

<p><img src="docs/images/series.jpg" alt="The page of a series: its cover, a button to read the first volume, and the covers of the volumes"></p>

## Controls

| Button | Everywhere | In a book |
|---|---|---|
| Directions | Move | Turn the pages, or move in an enlarged one |
| A | Open | Go on |
| L1, R1 | Move by three lines | Go back, go on |
| L2, R2 | | Make smaller or larger |
| Y | | Show the controls |
| Menu | Show what can be done with a book | Show the controls |
| B | Go back | Leave the book |

With a finger, touch the sides of a page or swipe to turn it, pinch to enlarge it, and touch its middle for the controls. Hold a book for what can be done with it. On a keyboard, use the arrows, Enter and Escape.

## Files on a drive

A series is a directory with its name, or files that share it:

```
Series/Series T01.cbz
Series/Series Chapter 12.5.cbz
Series v03 - Title.cbz
```

The pictures show Little Nemo in Slumberland by Winsor McCay, [credited here](docs/images/README.md). Reader comes without books, and is not affiliated with Komga, Kavita or Jellyfin. Before changing its code, read its [working rules](AGENTS.md).
