//! The simulator's program: see the library.

#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

use std::process::ExitCode;

use femtochess_sim::{Args, run};

fn main() -> ExitCode {
    match run(&Args::of_the_command_line()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("femtochess-sim: {e}");
            ExitCode::FAILURE
        }
    }
}
