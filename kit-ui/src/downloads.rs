//! How the view is told of a copy, for the words of `DownloadWords.qml`.

use bathynomos_kit::downloads::Progress;

use crate::described::{Describe, Described};

/// Puts the `state` of a copy, and the part of it that is here (`progress`, from 0 to
/// 1) while it is copied.
pub fn put_progress(described: &mut Described, progress: Progress) {
    let state = match progress {
        Progress::Waiting => "waiting",
        Progress::WaitingForWifi => "wifi",
        Progress::Copying(part) => {
            described.put("progress", &part);
            "copying"
        }
        Progress::Done => "done",
        Progress::NoRoom => "no-room",
        Progress::Refused => "refused",
        Progress::Gone => "gone",
        Progress::Failed => "failed",
    };
    described.put_text("state", state);
}
