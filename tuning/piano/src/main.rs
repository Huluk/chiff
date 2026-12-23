//! `tune-piano <stage>`: the piano's recipe from the command line.

use std::process::ExitCode;

fn main() -> ExitCode {
    chiff_tune::recipe::main(tune_piano::PianoRecipe)
}
