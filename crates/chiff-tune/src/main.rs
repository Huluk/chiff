//! `chiff-tune data …`: the data cache from the command line;
//! `chiff-tune spectrogram …` and `compare …`: pictures of sound;
//! `chiff-tune verify …`: chiff's sounds checked.

use chiff_tune::{Result, Workspace, cache, fetch, spectrogram, verify};
use std::path::Path;
use std::process::ExitCode;

const USAGE: &str = "usage: chiff-tune data where
       chiff-tune data status <corpus | manifest.tsv>
       chiff-tune data fetch <corpus | manifest.tsv>
       chiff-tune data adopt <corpus | manifest.tsv> <folder>
       chiff-tune data scan <folder>
";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let ws = Workspace::here();
    let result: Result<bool> = match args[..] {
        [command @ ("spectrogram" | "compare"), ref rest @ ..] => {
            spectrogram::cli::run(command == "compare", rest).map(|()| true)
        }
        ["verify", ref rest @ ..] => verify::run(rest),
        ["data", "where"] => {
            println!("{}", ws.cache.root.display());
            Ok(true)
        }
        ["data", "status", corpus] => report(
            ws.manifest(corpus)
                .and_then(|m| cache::status(&ws.cache, &m)),
        ),
        ["data", "fetch", corpus] => report(
            ws.manifest(corpus)
                .and_then(|m| fetch::fetch(&ws.cache, &m)),
        ),
        ["data", "adopt", corpus, dir] => report(
            ws.manifest(corpus)
                .and_then(|m| cache::adopt(&ws.cache, &m, Path::new(dir))),
        ),
        ["data", "scan", dir] => cache::scan(Path::new(dir)).map(|files| {
            println!("path\tsha256\tbytes\turl\tsinger\tsplit\tnote");
            for (path, sha256, bytes) in files {
                println!("{path}\t{sha256}\t{bytes}\t-\t-\t-\t");
            }
            true
        }),
        _ => {
            eprintln!("{USAGE}{}\n{}", spectrogram::cli::USAGE, verify::USAGE);
            return ExitCode::from(2);
        }
    };
    match result {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::from(1),
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::from(2)
        }
    }
}

fn report(status: Result<cache::Status>) -> Result<bool> {
    let status = status?;
    println!("{}", status.summary());
    for path in status
        .differs
        .iter()
        .map(|p| ("differs", p))
        .chain(status.missing.iter().map(|p| ("missing", p)))
    {
        println!("{}\t{}", path.0, path.1);
    }
    Ok(status.complete())
}
