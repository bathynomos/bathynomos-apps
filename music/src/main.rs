//! The bathynomos-music program: see [`bathynomos_music::app`].

use std::env;
use std::process::ExitCode;

fn main() -> ExitCode {
    if bathynomos_music::app::main(env::args_os()) {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}
