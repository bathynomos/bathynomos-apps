//! The chapters that are marked in a file. libmpv reads them, as it knows all the ways
//! that formats have to write them.

use std::time::Duration;

use bathynomos_audio_core::book::Mark;
use libmpv2::Mpv;
use libmpv2::events::Event;

/// A server that is slow to answer has given up by then, in seconds.
const PATIENCE: f64 = 30.0;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("libmpv: {0}")]
    Mpv(#[from] libmpv2::Error),
    #[error("the file is not opened in time")]
    TooLate,
}

/// Those of the file at this path or this address, in order.
pub fn read(location: &str) -> Result<Vec<Mark>, Error> {
    let mpv = Mpv::with_initializer(|mpv| {
        mpv.set_option("vid", "no")?;
        mpv.set_option("vo", "null")?;
        mpv.set_option("ao", "null")?;
        mpv.set_option("pause", true)?;
        mpv.set_option("tls-verify", true)
    })?;
    mpv.command("loadfile", &[location])?;
    loop {
        match mpv.wait_event(PATIENCE) {
            Some(Ok(Event::FileLoaded)) => break,
            Some(Ok(_)) => {}
            Some(Err(error)) => return Err(error.into()),
            None => return Err(Error::TooLate),
        }
    }
    let count: i64 = mpv.get_property("chapter-list/count")?;
    let mut marks: Vec<_> = (0..count)
        .filter_map(|index| {
            let start = mpv.get_property::<f64>(&format!("chapter-list/{index}/time"));
            let title = mpv.get_property::<String>(&format!("chapter-list/{index}/title"));
            Some(Mark {
                // The first one of an MP3 is before its sound, which starts a little late.
                start: Duration::try_from_secs_f64(start.ok()?.max(0.0)).ok()?,
                title: title.ok().filter(|it| !it.trim().is_empty()),
            })
        })
        .collect();
    marks.sort_by_key(|mark| mark.start);
    Ok(marks)
}
