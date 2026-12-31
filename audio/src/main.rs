//! The bathynomos-audio program: see [`bathynomos_audio::app`].

use std::env;
use std::process::ExitCode;

fn main() -> ExitCode {
    if bathynomos_audio::app::main(env::args_os()) {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}
