//! `tune-harpsichord-stops <stage>`: the recipe from the command line.

use std::process::ExitCode;

fn main() -> ExitCode {
    chiff_tune::recipe::main(tune_harpsichord_stops::StopsRecipe)
}
