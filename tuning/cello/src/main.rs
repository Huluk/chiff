//! `tune-cello <stage>`: the cello's recipe from the command line;
//! `tune-cello listen <folder>`: the recorded passages, and chiff playing them.

use std::process::ExitCode;

fn main() -> ExitCode {
    tune_cello::main()
}
