//! `tune-flues <stage>`: the recipe of the flue stops from the command line;
//! `tune-flues listen <folder>`: notes as recorded and as
//! chiff plays them.

use chiff_tune::Workspace;
use std::path::Path;
use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [stage, folder] = &args[..] else {
        return chiff_tune::recipe::main(tune_flues::FluesRecipe);
    };
    if stage != "listen" {
        return chiff_tune::recipe::main(tune_flues::FluesRecipe);
    }
    match tune_flues::listen(&Workspace::here(), Path::new(folder)) {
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
