//! Downloading a corpus into the cache.
//!
//! Downloads go by `curl` over https only into `incoming/<corpus>/`,
//! emptied first, and stop past the manifest's size; each file is checked
//! against its row, and only when every one is in place do they move into
//! `raw/<corpus>/`. From an archive only
//! the files the manifest lists are written, by their listed paths, so no
//! entry can land outside the corpus's folder; nothing downloaded is run.

use crate::cache::{self, Cache, State, Status};
use crate::manifest::{Archive, Manifest, Row};
use crate::{Result, fail, io_at};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::Read;
use std::path::Path;
use std::process::Command;

/// Downloads the files of `manifest` not yet in place, from their own
/// `url` or else from the corpus's archive.
pub fn fetch(cache: &Cache, manifest: &Manifest) -> Result<Status> {
    let mut needed = Vec::new();
    for row in &manifest.rows {
        if cache::compare(&cache.file(&manifest.corpus, row), row)? != State::Ok {
            needed.push(row);
        }
    }
    if needed.is_empty() {
        return cache::status(cache, manifest);
    }
    crate::manifest::check_corpus(&manifest.corpus)?;
    let from_archive: BTreeMap<&str, &Row> = needed
        .iter()
        .filter(|row| row.url.is_none())
        .map(|row| (row.path.as_str(), *row))
        .collect();
    let archive = match &manifest.archive {
        _ if from_archive.is_empty() => None,
        Some(archive) => Some(archive),
        None => {
            return fail(format!(
                "{}: {} files have no url and the corpus no archive; adopt a copy",
                manifest.corpus,
                from_archive.len()
            ));
        }
    };
    let incoming = cache.incoming(&manifest.corpus);
    match fs::symlink_metadata(&incoming) {
        Ok(meta) if meta.is_dir() => fs::remove_dir_all(&incoming).map_err(io_at(&incoming))?,
        Ok(_) => fs::remove_file(&incoming).map_err(io_at(&incoming))?,
        Err(_) => {}
    }
    let files = incoming.join("files");
    fs::create_dir_all(&files).map_err(io_at(&files))?;
    for row in &needed {
        if let Some(url) = &row.url {
            download(url, &files.join(&row.path), Some(row.bytes))?;
        }
    }
    if let Some(archive) = archive {
        let zip = incoming.join("archive.zip");
        download(&archive.url, &zip, Some(archive.bytes))?;
        unpack(&zip, archive, &from_archive, &files)?;
    }
    install(cache, manifest, &needed, &files)?;
    fs::remove_dir_all(&incoming).map_err(io_at(&incoming))?;
    cache::status(cache, manifest)
}

fn unpack(zip: &Path, archive: &Archive, wanted: &BTreeMap<&str, &Row>, to: &Path) -> Result<()> {
    let bytes = fs::metadata(zip).map_err(io_at(zip))?.len();
    if bytes != archive.bytes {
        return fail(format!(
            "{}: archive of {bytes} bytes, the manifest says {}",
            archive.url, archive.bytes
        ));
    }
    if cache::sha256_file(zip)? != archive.sha256 {
        return fail(format!(
            "{}: archive sha256 differs from the manifest's",
            archive.url
        ));
    }
    extract(zip, archive.prefix.as_deref(), wanted, to)
}

fn install(cache: &Cache, manifest: &Manifest, rows: &[&Row], files: &Path) -> Result<()> {
    for row in rows {
        match cache::compare(&files.join(&row.path), row)? {
            State::Ok => {}
            State::Missing => return fail(format!("{}: not in the download", row.path)),
            State::Differs => {
                return fail(format!("{}: download differs from the manifest", row.path));
            }
        }
    }
    for row in rows {
        let staged = files.join(&row.path);
        let dest = cache.file(&manifest.corpus, row);
        if fs::symlink_metadata(&dest).is_ok() {
            fs::remove_file(&dest).map_err(io_at(&dest))?;
        }
        if let Some(parent) = dest.parent() {
            fs::create_dir_all(parent).map_err(io_at(parent))?;
        }
        fs::rename(&staged, &dest).map_err(io_at(&dest))?;
    }
    Ok(())
}

fn download(url: &str, to: &Path, bytes: Option<u64>) -> Result<()> {
    if !url.starts_with("https://") {
        return fail(format!("{url}: not https"));
    }
    if let Some(parent) = to.parent() {
        fs::create_dir_all(parent).map_err(io_at(parent))?;
    }
    let status = curl(url, to, bytes)
        .status()
        .map_err(|e| crate::Error::new(format!("curl: {e}")))?;
    if !status.success() {
        return fail(format!("{url}: curl failed ({status})"));
    }
    Ok(())
}

/// `curl` fetching `url` to `to`, refusing more than `bytes` plus one
/// where the size is known.
fn curl(url: &str, to: &Path, bytes: Option<u64>) -> Command {
    let mut command = Command::new("curl");
    command
        .args([
            "--proto",
            "=https",
            "--proto-redir",
            "=https",
            "--fail",
            "--location",
        ])
        .args([
            "--max-redirs",
            "10",
            "--retry",
            "2",
            "--silent",
            "--show-error",
            "--globoff",
        ])
        .args(["--connect-timeout", "30", "--max-time", "21600"])
        .arg("--output")
        .arg(to)
        .arg(url);
    if let Some(bytes) = bytes {
        command
            .arg("--max-filesize")
            .arg(bytes.saturating_add(1).to_string());
    }
    command
}

/// Writes the entries of the zip at `zip` that are `wanted` (by path
/// inside `prefix`, a leading `./` dropped) under `to`, each at most its
/// row's size plus one byte, so a size check catches a larger one;
/// refused where two entries name one file.
pub(crate) fn extract(
    zip: &Path,
    prefix: Option<&str>,
    wanted: &BTreeMap<&str, &Row>,
    to: &Path,
) -> Result<()> {
    let file = fs::File::open(zip).map_err(io_at(zip))?;
    let bad = |e: zip::result::ZipError| crate::Error::new(format!("{}: {e}", zip.display()));
    let mut archive = zip::ZipArchive::new(file).map_err(bad)?;
    let mut written = BTreeSet::new();
    for i in 0..archive.len() {
        let Some(name) = archive.name_for_index(i) else {
            continue;
        };
        let name = name.map_err(bad)?.into_owned();
        let plain = name.strip_prefix("./").unwrap_or(&name);
        let inside = match prefix {
            Some(p) => plain.strip_prefix(p).and_then(|n| n.strip_prefix('/')),
            None => Some(plain),
        };
        let Some(row) = inside.and_then(|n| wanted.get(n)) else {
            continue;
        };
        let mut entry = archive.by_index(i).map_err(bad)?;
        if entry.is_dir() {
            continue;
        }
        if entry.is_symlink() {
            return fail(format!("{name}: a link in the archive"));
        }
        if !written.insert(row.path.as_str()) {
            return fail(format!("{}: twice in the archive", row.path));
        }
        let out = to.join(&row.path);
        if let Some(parent) = out.parent() {
            fs::create_dir_all(parent).map_err(io_at(parent))?;
        }
        let mut f = fs::File::create(&out).map_err(io_at(&out))?;
        std::io::copy(&mut (&mut entry).take(row.bytes.saturating_add(1)), &mut f)
            .map_err(io_at(&out))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cache::tests::{manifest_of, manifest_text, scratch};
    use crate::manifest::tests::ZEROS;
    use std::io::Write;
    use zip::unstable::write::FileOptionsExt;
    use zip::write::SimpleFileOptions;

    #[test]
    fn extracts_listed_files_only() {
        let dir = scratch("extract");
        let zip_path = dir.join("a.zip");
        let mut w = zip::ZipWriter::new(fs::File::create(&zip_path).unwrap());
        for (name, body) in [
            ("set/a/x.wav", "x"),
            ("set/../../evil", "e"),
            ("set/y.wav", "yyyy"),
            ("./set/z.wav", "z"),
            ("other.txt", "o"),
        ] {
            w.start_file(name, SimpleFileOptions::default()).unwrap();
            w.write_all(body.as_bytes()).unwrap();
        }
        let locked = SimpleFileOptions::default()
            .with_deprecated_encryption(b"key")
            .unwrap();
        w.start_file("set/locked.bin", locked).unwrap();
        w.write_all(b"unwanted").unwrap();
        w.finish().unwrap();
        let m = manifest_of(&[
            ("a/x.wav", b"x", "-", "-"),
            ("y.wav", b"y", "-", "-"),
            ("z.wav", b"z", "-", "-"),
        ]);
        let wanted: BTreeMap<&str, &Row> = m.rows.iter().map(|r| (r.path.as_str(), r)).collect();
        let to = dir.join("files");
        extract(&zip_path, Some("set"), &wanted, &to).unwrap();
        let mut found: Vec<_> = cache::scan(&dir)
            .unwrap()
            .into_iter()
            .map(|f| (f.0, f.2))
            .collect();
        found.retain(|f| f.0 != "a.zip");
        assert_eq!(
            found,
            [
                ("files/a/x.wav".to_string(), 1),
                ("files/y.wav".to_string(), 2),
                ("files/z.wav".to_string(), 1)
            ]
        );
        assert_eq!(
            cache::compare(&to.join("y.wav"), &m.rows[1]).unwrap(),
            State::Differs
        );
        let mut huge = m.rows[1].clone();
        huge.bytes = u64::MAX;
        let to = dir.join("huge");
        extract(
            &zip_path,
            Some("set"),
            &BTreeMap::from([("y.wav", &huge)]),
            &to,
        )
        .unwrap();
        assert_eq!(fs::read(to.join("y.wav")).unwrap(), b"yyyy");
        let wrong = Archive {
            url: "https://example.org/a.zip".to_string(),
            sha256: ZEROS.to_string(),
            bytes: fs::metadata(&zip_path).unwrap().len(),
            prefix: Some("set".to_string()),
        };
        let err = unpack(&zip_path, &wrong, &wanted, &dir.join("wrong")).unwrap_err();
        assert!(err.to_string().contains("sha256 differs"), "{err}");
        let larger = Archive {
            bytes: wrong.bytes - 1,
            ..wrong.clone()
        };
        let err = unpack(&zip_path, &larger, &wanted, &dir.join("wrong")).unwrap_err();
        assert!(err.to_string().contains("bytes"), "{err}");
        let twice_path = dir.join("twice.zip");
        let mut w = zip::ZipWriter::new(fs::File::create(&twice_path).unwrap());
        for name in ["set/y.wav", "./set/y.wav"] {
            w.start_file(name, SimpleFileOptions::default()).unwrap();
            w.write_all(b"y").unwrap();
        }
        w.finish().unwrap();
        let err = extract(&twice_path, Some("set"), &wanted, &dir.join("twice")).unwrap_err();
        assert!(err.to_string().contains("twice"), "{err}");
        let link_path = dir.join("link.zip");
        let mut w = zip::ZipWriter::new(fs::File::create(&link_path).unwrap());
        w.add_symlink("set/y.wav", "/etc/passwd", SimpleFileOptions::default())
            .unwrap();
        w.finish().unwrap();
        let err = extract(&link_path, Some("set"), &wanted, &dir.join("link")).unwrap_err();
        assert!(err.to_string().contains("a link"), "{err}");
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn curl_is_bounded() {
        let command = curl("https://example.org/[1-2].wav", Path::new("x"), Some(5));
        let args: Vec<&str> = command.get_args().map(|a| a.to_str().unwrap()).collect();
        for flag in ["--globoff", "--connect-timeout", "--max-time"] {
            assert!(args.contains(&flag), "{flag}");
        }
        assert!(args.windows(2).any(|w| w == ["--max-filesize", "6"]));
    }

    #[test]
    fn fetch_refuses_before_downloading() {
        let dir = scratch("fetch");
        let cache = Cache::new(dir.join("cache"));
        let text = manifest_text(&[("a.wav", b"a", "-", "-"), ("b.wav", b"b", "-", "-")]).replacen(
            "\t-\t-\t-\t\n",
            "\thttps://127.0.0.1:1/a.wav\t-\t-\t\n",
            1,
        );
        let m = Manifest::parse(&text).unwrap();
        let err = fetch(&cache, &m).unwrap_err();
        assert!(err.to_string().contains("no archive"), "{err}");
        assert!(fs::symlink_metadata(cache.incoming("toy")).is_err());
        #[cfg(unix)]
        {
            fs::create_dir_all(cache.root.join("incoming")).unwrap();
            std::os::unix::fs::symlink(dir.join("gone"), cache.incoming("toy")).unwrap();
            let one = Manifest {
                rows: m.rows[..1].to_vec(),
                ..m.clone()
            };
            let err = fetch(&cache, &one).unwrap_err();
            assert!(err.to_string().contains("curl"), "{err}");
            assert!(
                fs::symlink_metadata(cache.incoming("toy"))
                    .unwrap()
                    .is_dir()
            );
        }
        let err = download("http://example.org/a.wav", &dir.join("a"), None).unwrap_err();
        assert!(err.to_string().contains("not https"), "{err}");
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn installs_only_when_every_file_checks() {
        let dir = scratch("install");
        let cache = Cache::new(dir.join("cache"));
        let m = manifest_of(&[("a/x.wav", b"x", "-", "-"), ("y.wav", b"y", "-", "-")]);
        let rows: Vec<&Row> = m.rows.iter().collect();
        let files = dir.join("files");
        fs::create_dir_all(files.join("a")).unwrap();
        fs::write(files.join("a/x.wav"), b"x").unwrap();
        assert!(install(&cache, &m, &rows, &files).is_err());
        assert_eq!(cache::status(&cache, &m).unwrap().ok, 0);
        fs::write(files.join("y.wav"), b"y").unwrap();
        install(&cache, &m, &rows, &files).unwrap();
        assert!(cache::status(&cache, &m).unwrap().complete());
        fs::remove_dir_all(&dir).unwrap();
    }
}
