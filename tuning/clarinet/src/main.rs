//! `tune-clarinet <stage>`: the clarinet's recipe from the command line;
//! `tune-clarinet kinds`: how far the kinds of clarinet differ.

use chiff_tune::Workspace;
use std::process::ExitCode;

fn main() -> ExitCode {
    if !std::env::args().skip(1).eq(["kinds"]) {
        return chiff_tune::recipe::main(tune_clarinet::ClarinetRecipe);
    }
    match tune_clarinet::kinds::report(&Workspace::here()) {
        Ok(text) => {
            print!("{text}");
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::from(2)
        }
    }
}
