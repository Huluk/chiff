//! The cello plucked: each string close to one recorded, slipping off a fingertip,
//! the body tapped with it, alone or several rolled in a chord, at note loudness.

use super::{key_on, pitch_limit as bowed_limit, plucks};
use crate::instrument::Cello;
use crate::instrument::harp::roll;
use crate::plan::MIN_CLIP;
use crate::renderer::Scratch;
use crate::signal::from_db;
use crate::sound::{Chord, Direction, Note, pitch_order};
use crate::synth::curve::Curve;
use crate::synth::modal_string::HIGHEST_PARTIAL;
use crate::synth::plucked::{self, Body, PluckedNote, Pressed, STOPS_FOR, Strings, render, stop};
use crate::synth::render_rate;
use crate::time::{Micros, samples_for};

/// How long in ms a string takes to slip off the finger, by note.
const SLIPS: &Curve = &[(36, 6.0), (57, 6.0), (69, 1.5)];

/// How long a string takes to fall to 1/e once the left hand lets go of it or the
/// right lies down on it, in s: as a harp's, for want of recordings.
const STOPPED: f64 = 0.028;

/// From one string of a chord to the next, as the thumb crosses them, at seed 0;
/// other seeds roll up to twice as quickly.
const GAP: Micros = Micros(50_000);

/// How long a release sounds.
pub(crate) const RELEASE: Micros = STOPS_FOR;

const STRINGS: Strings = Strings {
    recorded: plucks::STRINGS,
    varies: plucks::VARIES,
    fades: plucks::FADES,
    emphasis: Pressed {
        brighter: plucks::BRIGHTER,
        sooner: plucks::SOONER,
    },
    slips: SLIPS,
    body: Body::Tapped(plucks::TAPS, plucks::TAPPED_HARDER),
};

/// The lowest pitch it cannot render at `rate`: as bowed, its fundamental kept.
pub(crate) fn pitch_limit(rate: u32) -> f64 {
    bowed_limit(rate).min(HIGHEST_PARTIAL * f64::from(render_rate(rate)))
}

/// When the string at `hz` plucked at `emphasis` is heard to start.
pub(crate) fn attack_point(hz: f64, emphasis: f64) -> Micros {
    plucked::attack_point(SLIPS, hz, emphasis)
}

/// When each string at `hz` starts as the thumb rolls them in `direction`.
pub(crate) fn natural_offsets(hz: &[f64], direction: Direction, seed: u64) -> Vec<Micros> {
    roll::offsets(GAP, hz, direction, seed)
}

/// Appends the string of `note`, `cello`'s, to `out` at `rate`; returns how many
/// samples it appended.
pub(crate) fn render_note(
    cello: &Cello,
    note: &Note,
    rate: u32,
    scratch: &mut Scratch,
    out: &mut Vec<f32>,
) -> usize {
    render(
        &STRINGS,
        &[alone(cello, note)],
        note.length,
        rate,
        scratch,
        out,
    )
}

/// Appends what sounds of [`render_note`]'s string from the end of `note` on,
/// stopped there; returns how many samples it appended.
pub(crate) fn let_go(
    cello: &Cello,
    note: &Note,
    rate: u32,
    scratch: &mut Scratch,
    out: &mut Vec<f32>,
) -> usize {
    let held = samples_for(note.length, rate) as usize;
    let note = alone(cello, note);
    stop(
        &STRINGS,
        &[note],
        MIN_CLIP,
        held,
        STOPPED,
        rate,
        scratch,
        out,
    )
}

/// Appends `chord`, checked, on `cello`, each string starting at its offset in
/// `starts`, to `out` at `rate`; returns how many samples it appended.
pub(crate) fn render_chord(
    cello: &Cello,
    chord: &Chord,
    starts: &[Micros],
    rate: u32,
    scratch: &mut Scratch,
    out: &mut Vec<f32>,
) -> usize {
    let strings = rolled(cello, chord, starts);
    render(&STRINGS, &strings, chord.length, rate, scratch, out)
}

/// Appends what sounds of [`render_chord`]'s chord from sample `held` on, all
/// strings stopped there; returns how many samples it appended.
pub(crate) fn let_go_chord(
    cello: &Cello,
    chord: &Chord,
    starts: &[Micros],
    held: usize,
    rate: u32,
    scratch: &mut Scratch,
    out: &mut Vec<f32>,
) -> usize {
    let strings = rolled(cello, chord, starts);
    stop(
        &STRINGS,
        &strings,
        chord.length,
        held,
        STOPPED,
        rate,
        scratch,
        out,
    )
}

fn alone(cello: &Cello, note: &Note) -> PluckedNote {
    PluckedNote {
        frequency: note.hz,
        key: key_on(cello, note.hz),
        start: Micros(0),
        gain: 1.0,
        emphasis: note.emphasis,
        seed: note.seed,
    }
}

/// The strings of `chord`, from the lowest up, each starting at its offset in
/// `starts`, a little stronger or weaker as the seed draws it.
fn rolled(cello: &Cello, chord: &Chord, starts: &[Micros]) -> Vec<PluckedNote> {
    let hz = &chord.hz;
    let string = |(place, i): (usize, usize)| {
        let accent = match &chord.accent {
            Some(accent) if hz[i] == hz[accent.index] => from_db(accent.boost_db),
            _ => 1.0,
        };
        PluckedNote {
            frequency: hz[i],
            key: key_on(cello, hz[i]),
            start: starts[i],
            gain: accent * from_db(roll::level_db(place, hz.len(), chord.seed)),
            emphasis: chord.emphasis.get(i).copied().unwrap_or(0.0),
            seed: chord.seed,
        }
    };
    pitch_order(hz)
        .into_iter()
        .enumerate()
        .map(string)
        .collect()
}

/// What the recipe (`tuning/cello-pizzicato`) sees of the constants here.
#[cfg(feature = "tuning")]
pub(crate) mod tuning {
    use super::*;
    use crate::synth::plucked::heard_on;
    pub use crate::synth::plucked::{PluckedString, Tap};

    /// The strings recorded, each its key and its swings.
    pub fn strings() -> &'static [PluckedString<'static>] {
        plucks::STRINGS
    }

    /// The body's resonances, and by how many dB more an emphasis of 1 taps them.
    pub fn body() -> (&'static [Tap], f64) {
        (plucks::TAPS, plucks::TAPPED_HARDER)
    }

    /// How much one pluck differs from another, as of the harp.
    pub fn varies() -> (&'static [f64], f64) {
        (plucks::VARIES, plucks::FADES)
    }

    /// What an emphasis of 1 adds, as of the harp.
    pub fn emphasis() -> [&'static [(i32, f64)]; 2] {
        [plucks::BRIGHTER, plucks::SOONER]
    }

    /// What was chosen by hand: how long a string takes to slip off the finger, in
    /// ms by note, to fall to 1/e once stopped, and from one string of a chord to the
    /// next, in ms.
    pub fn chosen() -> Vec<(String, f64)> {
        let slips = SLIPS.iter();
        let mut chosen: Vec<_> = slips
            .map(|(note, ms)| (format!("slips.{note}"), *ms))
            .collect();
        chosen.push(("stopped_ms".to_string(), 1000.0 * STOPPED));
        chosen.push(("gap_ms".to_string(), GAP.0 as f64 / 1000.0));
        chosen
    }

    /// The first 0.8 s of a note at `hz` on `string` with a body of `taps`, before it
    /// is levelled, at 48 kHz; its loudness in LUFS and its peak. The string slips off
    /// the finger within `slip` ms, if given.
    pub fn heard(
        taps: &[Tap],
        string: PluckedString<'_>,
        hz: f64,
        slip: Option<f64>,
    ) -> (Vec<f64>, f64, f64) {
        let of = Strings {
            body: Body::Tapped(taps, 0.0),
            ..STRINGS
        };
        heard_on(&of, string, hz, slip)
    }
}

#[cfg(test)]
mod tests {
    use crate::{
        Capability, Cello, CelloTechnique, Chord, Direction, Error, Instrument, InstrumentKind,
        Micros, Note, Onset, Renderer, Sound,
    };

    fn plucked() -> Instrument {
        Instrument::Cello(Cello::default().technique(CelloTechnique::Pizzicato))
    }

    /// How much the slope of `samples` changes from one to the next: more where high
    /// partials are stronger, and hardly by those below 400 Hz, which an emphasis leaves.
    fn brightness(samples: &[f32]) -> f32 {
        let power = |of: &mut dyn Iterator<Item = f32>| of.map(|v| v * v).sum::<f32>();
        let steps = power(&mut samples.windows(3).map(|w| w[2] - 2.0 * w[1] + w[0]));
        steps / power(&mut samples.iter().copied())
    }

    #[test]
    fn is_brighter_the_stronger_it_is_plucked() {
        let mut renderer = Renderer::new(48_000).unwrap();
        for hz in [65.4, 98.0, 220.0] {
            let mut heard = |emphasis| {
                let note = Note::new(plucked(), hz, Micros(600_000)).emphasis(emphasis);
                brightness(&renderer.render(&Sound::Note(note)).unwrap().samples)
            };
            let [soft, medium, strong] = [-1.0, 0.0, 1.0].map(&mut heard);
            assert!(
                soft < medium && medium < strong,
                "{hz}: {soft} {medium} {strong}"
            );
        }
    }

    #[test]
    fn rolls_a_chord_from_the_lowest_string() {
        let hz = [146.8, 73.4, 110.0];
        let starts = Chord::natural_offsets(&plucked(), &hz, Direction::Rising, &[], 0).unwrap();
        assert!(starts[1] < starts[2] && starts[2] < starts[0]);
    }

    #[test]
    fn refuses_what_only_the_bow_does() {
        let mut renderer = Renderer::new(48_000).unwrap();
        let tongued = Onset::Tongued {
            attack_fraction: 0.5,
        };
        let note = Note::new(plucked(), 110.0, Micros(500_000)).onset(tongued);
        let refused = Error::Unsupported {
            instrument: InstrumentKind::PluckedCello,
            what: Capability::Tongued,
        };
        assert_eq!(renderer.render(&Sound::Note(note)), Err(refused));
        assert!(!plucked().supports(Capability::Slur));
    }
}
