//! Reads the chapters of files, in the formats that books have.

mod common;

use std::error::Error;
use std::fs;
use std::time::Duration;

use bathynomos_audio::marks;
use common::make;

/// What an encoder can put before the sound.
const ENCODER: Duration = Duration::from_millis(50);
const CHAPTERS: &str = ";FFMETADATA1
[CHAPTER]
TIMEBASE=1/1000
START=0
END=1000
title=Le récif
[CHAPTER]
TIMEBASE=1/1000
START=1000
END=3000
title=La tempête
";

#[test]
fn every_format_tells_its_chapters() -> Result<(), Box<dyn Error>> {
    let directory = tempfile::tempdir()?;
    let chapters = directory.path().join("chapters.txt");
    fs::write(&chapters, CHAPTERS)?;
    let sound = "-f lavfi -i sine=d=3 -f ffmetadata -i";
    let mapped = ["-map", "0", "-map_metadata", "1", "-map_chapters", "1"];
    let more: Vec<_> = std::iter::once(chapters.to_string_lossy().into_owned())
        .chain(mapped.map(str::to_owned))
        .collect();
    let more: Vec<_> = more.iter().map(String::as_str).collect();
    for format in ["m4b", "mp3", "mka", "opus"] {
        let book = directory.path().join(format!("book.{format}"));
        make(sound, &more, &book)?;
        let marks::Told { marks, length } = marks::read(&book.to_string_lossy())?;
        let gap = length.map(|it| it.abs_diff(Duration::from_secs(3)));
        assert!(gap.is_some_and(|gap| gap < ENCODER), "{format}: {gap:?}");
        let titles: Vec<_> = marks.iter().map(|it| it.title.as_deref()).collect();
        assert_eq!(titles, [Some("Le récif"), Some("La tempête")], "{format}");
        for (mark, expected) in marks.iter().zip([0, 1]) {
            let gap = mark.start.abs_diff(Duration::from_secs(expected));
            assert!(gap < ENCODER, "{format}: {gap:?}");
        }
    }
    Ok(())
}

#[test]
fn a_file_without_chapters_has_no_marks_and_one_that_is_gone_fails() -> Result<(), Box<dyn Error>> {
    let directory = tempfile::tempdir()?;
    let song = directory.path().join("song.flac");
    make("-f lavfi -i sine=d=1", &[], &song)?;
    assert_eq!(marks::read(&song.to_string_lossy())?.marks, []);
    let gone = directory.path().join("gone.flac");
    assert!(marks::read(&gone.to_string_lossy()).is_err());
    Ok(())
}
