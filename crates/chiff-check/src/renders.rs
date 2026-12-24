//! The renders of the cases, and as kept in a folder: `sounds.tsv`, a line
//! per sound (name, instrument, revision, rate, count of samples), and
//! `samples.f32`, their samples one after another, little-endian.

use std::fs;
use std::path::Path;

use chiff::{Renderer, revision};

use crate::cases::cases;

#[derive(Debug, Clone, PartialEq)]
pub struct Render {
    pub name: String,
    pub instrument: String,
    pub revision: u32,
    pub rate: u32,
    pub samples: Vec<f32>,
}

/// Every case rendered by this build of chiff.
pub fn render() -> Result<Vec<Render>, String> {
    cases()
        .into_iter()
        .map(|case| {
            let failed = |e: chiff::Error| format!("{}: {e}", case.name);
            let mut renderer = Renderer::new(case.rate)
                .map_err(failed)?
                .with_data(chiff_organ::data());
            let kind = match &case.sound {
                chiff::Sound::Note(note) | chiff::Sound::Release(note) => note.instrument.kind(),
                chiff::Sound::Run(run) => run.instrument.kind(),
                chiff::Sound::Chord(chord) => chord.instrument.kind(),
                chiff::Sound::Hit(hit) => hit.instrument.kind(),
                other => return Err(format!("{}: of what instrument? {other:?}", case.name)),
            };
            Ok(Render {
                samples: renderer.render(&case.sound).map_err(failed)?.samples,
                name: case.name,
                instrument: format!("{kind:?}"),
                revision: revision(kind),
                rate: case.rate,
            })
        })
        .collect()
}

pub fn write(folder: &Path, renders: &[Render]) -> Result<(), String> {
    let mut list = String::new();
    let mut samples = Vec::new();
    for r in renders {
        list += &format!(
            "{}\t{}\t{}\t{}\t{}\n",
            r.name,
            r.instrument,
            r.revision,
            r.rate,
            r.samples.len()
        );
        samples.extend(r.samples.iter().flat_map(|s| s.to_le_bytes()));
    }
    let failed = |e| format!("{}: {e}", folder.display());
    fs::create_dir_all(folder).map_err(failed)?;
    fs::write(folder.join("sounds.tsv"), list).map_err(failed)?;
    fs::write(folder.join("samples.f32"), samples).map_err(failed)
}

pub fn read(folder: &Path) -> Result<Vec<Render>, String> {
    let failed = |e| format!("{}: {e}", folder.display());
    let list = fs::read_to_string(folder.join("sounds.tsv")).map_err(failed)?;
    let bytes = fs::read(folder.join("samples.f32")).map_err(failed)?;
    let (samples, rest) = bytes.as_chunks::<4>();
    let mut samples = samples.iter().map(|&b| f32::from_le_bytes(b));
    let mut renders = Vec::new();
    for line in list.lines() {
        let broken = || format!("{}: sounds.tsv: {line}", folder.display());
        let fields: Vec<&str> = line.split('\t').collect();
        let [name, instrument, revision, rate, count] = fields[..] else {
            return Err(broken());
        };
        let count = count.parse().map_err(|_| broken())?;
        let render = Render {
            name: name.to_string(),
            instrument: instrument.to_string(),
            revision: revision.parse().map_err(|_| broken())?,
            rate: rate.parse().map_err(|_| broken())?,
            samples: samples.by_ref().take(count).collect(),
        };
        if render.samples.len() != count {
            return Err(broken());
        }
        renders.push(render);
    }
    if samples.next().is_some() || !rest.is_empty() {
        return Err(format!(
            "{}: more samples than sounds.tsv lists",
            folder.display()
        ));
    }
    Ok(renders)
}
