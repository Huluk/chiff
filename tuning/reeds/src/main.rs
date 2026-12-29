//! `tune-reeds <stage>`: the recipe of the reeds from the command line;
//! `tune-reeds listen <folder>`: notes as recorded and as chiff plays them.

use chiff_tune::Workspace;
use std::path::Path;
use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match &args[..] {
        [stage, folder] if stage == "listen" => {
            match tune_reeds::listen(&Workspace::here(), Path::new(folder)) {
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
        _ => chiff_tune::recipe::main(tune_reeds::ReedsRecipe),
    }
}
