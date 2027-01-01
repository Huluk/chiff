//! Renders chiff's sounds and compares them, see README.md.

mod cases;
mod compare;
// But for two functions, for the tests.
#[cfg_attr(not(test), allow(dead_code))]
mod faults;
mod renders;
#[cfg(test)]
mod repeats;
mod tunes;

use std::path::Path;
use std::process::ExitCode;

use compare::Outcome;

const USAGE: &str = "usage: chiff-check render FOLDER
       chiff-check versions BASE HEAD
       chiff-check platforms FOLDER FOLDER...
       chiff-check tunes [COUNT]";

fn run(args: &[&str]) -> Result<Outcome, String> {
    let read = |folder: &str| renders::read(Path::new(folder));
    match args {
        ["render", folder] => {
            let rendered = renders::render()?;
            renders::write(Path::new(folder), &rendered)?;
            Ok(Outcome {
                report: format!("{} sounds in {folder}\n", rendered.len()),
                faults: Vec::new(),
            })
        }
        ["versions", base, head] => Ok(compare::versions(&read(base)?, &read(head)?)),
        ["platforms", folders @ ..] => {
            let all = folders
                .iter()
                .map(|folder| {
                    let path = Path::new(folder);
                    let name = path.file_name().unwrap_or(path.as_os_str());
                    Ok((name.to_string_lossy().into_owned(), read(folder)?))
                })
                .collect::<Result<Vec<_>, String>>()?;
            Ok(compare::platforms(&all))
        }
        ["tunes", count @ ..] => {
            let count = match count {
                [] => usize::MAX,
                [count] => count.parse().map_err(|_| USAGE)?,
                _ => return Err(USAGE.to_string()),
            };
            Ok(Outcome {
                report: tunes::report(count)?,
                faults: Vec::new(),
            })
        }
        _ => Err(USAGE.to_string()),
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    match run(&args) {
        Ok(Outcome { report, faults }) => {
            print!("{report}");
            for fault in &faults {
                println!("\nFAIL {fault}");
            }
            if faults.is_empty() {
                ExitCode::SUCCESS
            } else {
                ExitCode::FAILURE
            }
        }
        Err(message) => {
            eprintln!("{message}");
            ExitCode::from(2)
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    #[test]
    fn writes_and_reads_every_case() {
        let rendered = crate::renders::render().expect("cases chiff renders");
        let names: HashSet<&str> = rendered.iter().map(|r| r.name.as_str()).collect();
        assert_eq!(names.len(), rendered.len(), "two cases of one name");
        let folder = std::env::temp_dir().join(format!("chiff-check-{}", std::process::id()));
        crate::renders::write(&folder, &rendered).expect("a folder to write");
        let read = crate::renders::read(&folder).expect("the folder written");
        std::fs::remove_dir_all(&folder).expect("the folder written");
        assert!(read == rendered);
    }
}
