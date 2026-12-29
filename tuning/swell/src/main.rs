//! `tune-swell <stage>`: the swell box's recipe from the command line;
//! `tune-swell listen <folder>`: each recording closed, by its own box and by
//! chiff's.

use chiff_tune::Workspace;
use std::path::Path;
use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [stage, folder] = &args[..] else {
        return chiff_tune::recipe::main(tune_swell::SwellRecipe);
    };
    if stage != "listen" {
        return chiff_tune::recipe::main(tune_swell::SwellRecipe);
    }
    match tune_swell::listen(&Workspace::here(), Path::new(folder)) {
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
