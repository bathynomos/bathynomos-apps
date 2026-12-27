//! The bathynomos-reader program: see [`bathynomos_reader::app`].

use std::env;
use std::process::ExitCode;

fn main() -> ExitCode {
    if bathynomos_reader::app::main(env::args_os()) {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}
