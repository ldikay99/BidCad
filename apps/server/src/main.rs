//! `bidcad-server`: the program. The library beside it holds everything that tests drive.
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::todo, clippy::unimplemented)]

use std::process::ExitCode;

fn main() -> ExitCode {
    eprintln!("bidcad-server: nothing to serve yet (P15.2b)");
    ExitCode::FAILURE
}
