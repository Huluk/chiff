//! `tune-flute <stage>`: the flute's recipe from the command line.

use std::process::ExitCode;

fn main() -> ExitCode {
    chiff_tune::recipe::main(tune_flute::FluteRecipe)
}
