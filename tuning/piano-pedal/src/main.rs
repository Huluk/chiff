//! `tune-piano-pedal <stage>`: the recipe from the command line, and
//! `tune-piano-pedal listen FOLDER`: recorded notes under a half pedal and chiff's as
//! WAV files.

use chiff_tune::Workspace;
use std::path::Path;
use std::process::ExitCode;
use tune_piano_pedal::{PedalRecipe, listen};

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let [stage, folder] = &args[..]
        && stage == "listen"
    {
        return match listen(&Workspace::here(), Path::new(folder)) {
            Ok(written) => {
                println!("{written}");
                ExitCode::SUCCESS
            }
            Err(e) => {
                eprintln!("error: {e}");
                ExitCode::from(2)
            }
        };
    }
    chiff_tune::recipe::main(PedalRecipe)
}
