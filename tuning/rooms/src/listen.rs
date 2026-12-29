//! The rooms to listen to: the recorded clicks and chiff's, and dry sounds in
//! each room.

use crate::ROOMS;
use chiff::{Part, Room, RoomKind, Stereo, Timeline};
use chiff_tune::cache;
use chiff_tune::measure::audio::Audio;
use chiff_tune::play::write_wav;
use chiff_tune::{Error, Result, Workspace};
use std::path::Path;

/// How loud dry sounds are over their loudest 400 ms, in LUFS, quiet enough for
/// their peaks to be left alone; and the peak of the clicks.
const LOUDNESS: f64 = -20.0;
const PEAK: f32 = 0.5;

fn of_chiff(error: chiff::Error) -> Error {
    Error::new(error.to_string())
}

/// `sound` on a timeline of its own, `gain_db` louder, in `room` if any, and in
/// stereo if asked for.
fn timeline(sound: &Audio, gain_db: f64, room: Option<RoomKind>, wide: bool) -> Result<Timeline> {
    let samples: Vec<f32> = sound.samples.iter().map(|&v| v as f32).collect();
    let made = || {
        let room = room.map(Room::new);
        let mut timeline = Timeline::new(sound.rate)?.unlimited().room(room)?;
        if wide {
            timeline = timeline.stereo(Stereo::default())?;
        }
        timeline.add(Part::audio(samples, sound.rate)?.gain_db(gain_db))?;
        Ok(timeline)
    };
    made().map_err(of_chiff)
}

fn mixed(timeline: &Timeline) -> Vec<f32> {
    let mut out = vec![0.0; timeline.samples() as usize * timeline.channels()];
    timeline.mixer().fill(&mut out);
    out
}

/// Writes 32-bit float samples, a left and a right one in turns.
fn write_stereo(path: &Path, rate: u32, samples: &[f32]) -> Result<()> {
    let spec = hound::WavSpec {
        channels: 2,
        sample_rate: rate,
        bits_per_sample: 32,
        sample_format: hound::SampleFormat::Float,
    };
    let write = || {
        let mut wav = hound::WavWriter::create(path, spec)?;
        samples.iter().try_for_each(|&s| wav.write_sample(s))?;
        wav.finalize()
    };
    write().map_err(|e: hound::Error| Error::new(format!("{}: {e}", path.display())))
}

/// `samples` with their peak at [`PEAK`].
fn levelled(mut samples: Vec<f32>) -> Vec<f32> {
    let peak = samples.iter().fold(1e-9f32, |peak, s| peak.max(s.abs()));
    samples.iter_mut().for_each(|s| *s *= PEAK / peak);
    samples
}

/// Writes into `to` for each room `<room>-recording.wav` and `<room>-chiff.wav`,
/// a click in it (for `chiff-tune compare`), and of each WAV of `sounds`
/// `<name>-dry.wav` and `<name>-<room>.wav`, in stereo and as loud as each
/// other.
pub fn listen(ws: &Workspace, to: &Path, sounds: &[String]) -> Result<String> {
    std::fs::create_dir_all(to).map_err(|e| Error::new(format!("{}: {e}", to.display())))?;
    let mut written = Vec::new();
    for corpus in chiff_tune::recipe::Recipe::corpora(&crate::RoomsRecipe) {
        let manifest = ws.manifest(corpus)?;
        let row = &manifest.rows[0];
        let room = ROOMS.iter();
        let Some((name, kind)) = room.clone().find(|r| row.singer.as_deref() == Some(r.0)) else {
            return Err(Error::new(format!("{}: of no room", row.path)));
        };
        cache::verify(&ws.cache, &manifest, [row])?;
        let recorded = Audio::read_wav(&ws.cache.file(corpus, row))?;
        let click = Audio {
            samples: vec![1.0],
            rate: recorded.rate,
        };
        let own = mixed(&timeline(&click, 0.0, Some(*kind), false)?);
        let recorded = recorded.samples.iter().map(|&v| v as f32).collect();
        for (what, samples) in [("recording", recorded), ("chiff", own)] {
            let path = to.join(format!("{name}-{what}.wav"));
            write_wav(&path, click.rate, &levelled(samples))?;
            written.push(path.display().to_string());
        }
    }
    for sound in sounds {
        let path = Path::new(sound);
        let name = path.file_stem().and_then(|s| s.to_str()).unwrap_or("sound");
        let audio = Audio::read_wav(path)?;
        let rooms = ROOMS.map(|(name, kind)| (name, Some(kind)));
        for (room, kind) in [("dry", None)].into_iter().chain(rooms) {
            let measured = timeline(&audio, 0.0, kind, true)?.measure();
            let loudest = measured.map_or(f64::NAN, |m| m.loudest);
            if !loudest.is_finite() {
                return Err(Error::new(format!("{sound}: silent")));
            }
            let out = to.join(format!("{name}-{room}.wav"));
            let timeline = timeline(&audio, LOUDNESS - loudest, kind, true)?;
            write_stereo(&out, audio.rate, &mixed(&timeline))?;
            written.push(format!("{}: {loudest:.1} LUFS as it came", out.display()));
        }
    }
    Ok(written.join("\n"))
}
