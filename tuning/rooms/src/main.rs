//! `tune-rooms <stage>`: the rooms' recipe from the command line;
//! `tune-rooms listen <folder> [WAV ...]`: clicks and dry sounds in each room.

use chiff_tune::Workspace;
use std::path::Path;
use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [stage, folder, sounds @ ..] = &args[..] else {
        return chiff_tune::recipe::main(tune_rooms::RoomsRecipe);
    };
    if stage != "listen" {
        return chiff_tune::recipe::main(tune_rooms::RoomsRecipe);
    }
    match tune_rooms::listen::listen(&Workspace::here(), Path::new(folder), sounds) {
        Ok(text) => {
            println!("{text}");
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::from(2)
        }
    }
}
