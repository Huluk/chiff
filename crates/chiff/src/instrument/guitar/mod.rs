//! The guitar: Tontreffer's `synth/guitar.dart`, steel or nylon strings
//! plucked by a pick or a fingertip, alone or strummed in a chord, at
//! note loudness.

use crate::instrument::{Guitar, GuitarAttack, GuitarStrings};
use crate::renderer::Scratch;
use crate::synth::curve::Curve;
use crate::synth::loudness::with_note_loudness;
use crate::synth::modal_string::HIGHEST_PARTIAL;
use crate::synth::plucked::{
    Excitation, FingerPluck, PickPluck, PluckedModel, PluckedNote, keeps_a_partial,
    synthesize_plucked,
};
use crate::synth::render_rate;
use crate::time::Micros;

/// The lowest pitch the guitar cannot render at `rate`: its string keeps
/// no partial at or above [`HIGHEST_PARTIAL`] of the rate it renders at
/// ([`render_rate`]).
pub(crate) fn pitch_limit(rate: u32) -> f64 {
    HIGHEST_PARTIAL * f64::from(render_rate(rate))
}

/// Whether `guitar` renders `hz` at `rate`: below [`pitch_limit`], with
/// its string's first partial below it too, as the string counts it.
pub(crate) fn renders(guitar: &Guitar, hz: f64, rate: u32) -> bool {
    (1.0..pitch_limit(rate)).contains(&hz) && keeps_a_partial(hz, rate, kind(guitar).strings)
}

/// Appends the note at `hz` played alone on `guitar`, `length` long, to
/// `out` at `rate`; returns how many samples it appended. A pick pushes
/// the string aside for [`PICK_PUSH`] before it lets go.
pub(crate) fn render_note(
    guitar: &Guitar,
    hz: f64,
    length: Micros,
    rate: u32,
    scratch: &mut Scratch,
    out: &mut Vec<f32>,
) -> usize {
    let kind = kind(guitar);
    let string = match attack(guitar, kind) {
        GuitarAttack::Pick => PluckedNote {
            frequency: hz,
            start: PICK_PUSH,
            excitation: Excitation::Pick(kind.pick),
        },
        GuitarAttack::Finger => PluckedNote {
            frequency: hz,
            start: Micros(0),
            excitation: Excitation::Finger(FINGER),
        },
    };
    render(kind, &[string], length, rate, scratch, out)
}

/// A kind of guitar: its `strings`, the `chord_attack` it strums with
/// unless another is chosen, and how a `pick` sets its strings going.
struct Kind {
    strings: &'static PluckedModel,
    chord_attack: GuitarAttack,
    pick: PickPluck,
}

fn kind(guitar: &Guitar) -> &'static Kind {
    match guitar.strings {
        GuitarStrings::Steel => &STEEL,
        GuitarStrings::Nylon => &NYLON,
    }
}

/// The attack `guitar` plays with: its own, else the strings' chord
/// attack, on a note alone as in a strum.
fn attack(guitar: &Guitar, kind: &Kind) -> GuitarAttack {
    guitar.attack.unwrap_or(kind.chord_attack)
}

fn render(
    kind: &Kind,
    strings: &[PluckedNote<Excitation>],
    length: Micros,
    rate: u32,
    scratch: &mut Scratch,
    out: &mut Vec<f32>,
) -> usize {
    let start = out.len();
    synthesize_plucked(strings, rate, kind.strings, length, out);
    with_note_loudness(&mut out[start..], rate, &mut scratch.values);
    out.len() - start
}

/// Strings of steel, strummed with a pick.
static STEEL: Kind = Kind {
    strings: &STEEL_STRINGS,
    chord_attack: GuitarAttack::Pick,
    pick: PICK,
};

/// Strings of nylon, strummed with the fingers. A pick on them is a
/// guess, no recording of one being at hand: its corner lower and its
/// tick softer than on steel, the soft strings taking less of its snap.
/// With steel's pick, their high notes, short and dark, peaked 3 dB over
/// what the level of notes allows.
static NYLON: Kind = Kind {
    strings: &NYLON_STRINGS,
    chord_attack: GuitarAttack::Finger,
    pick: PickPluck {
        corner: 4000.0,
        tick: -8.0,
        ..PICK
    },
};

/// A fingertip on a string played alone: it rests 15 ms, the string
/// slips off it in 1.5 ms, as the wound strings of the Iowa guitar reach
/// their full level within 1–2 ms, and its touch rustles at most 42 dB
/// below the string, 35–55 in the Iowa recordings.
const FINGER: FingerPluck = FingerPluck {
    touch: Micros(15_000),
    release: Micros(1500),
    touch_level: 42.0,
    gain: 1.0,
};

/// A pick: the string snaps off it in 0.3 ms; partials above 8 kHz are
/// softened, by 18 dB per octave, by its width (under a fingertip the
/// higher notes reach further, and keep that; the strings' own softening
/// and treble losses are fitted to fingertips and do not apply, as the
/// recorded pick's treble dies far slower); its tick at most 4 dB above
/// the force of the string on the bridge, most of it above what the body
/// radiates. Fitted to chords strummed with a metal pick on a Yamaha
/// steel-string (NoiseCollector, Freesound, CC BY 3.0).
const PICK: PickPluck = PickPluck {
    release: Micros(300),
    corner: 8000.0,
    softening: 18.0,
    tick: 4.0,
    gain: 1.0,
};

/// Time a pick pushes a string played alone aside before it snaps off,
/// so that the note does not start on its tick.
const PICK_PUSH: Micros = Micros(2000);

/// The steel-string guitar's strings, fitted to Shinyguitar (Karoryfer,
/// CC0), an archtop with steel strings, but idealised so the tone changes
/// smoothly from low to high: the strike spreads over several points, the
/// body has no resonances of its own, and decay and brightness follow
/// curves over the range instead of each recorded note. Below 190 Hz the
/// body radiates less and less: the archtop of the recordings hardly
/// radiates the low E's fundamental, 38 dB below its loudest partial;
/// here at most 8 dB, like a flat-top, as a weak fundamental invites
/// singing an octave too high. Above 5.1 kHz the body and the microphone
/// take less of the high partials.
const STEEL_STRINGS: PluckedModel = PluckedModel {
    decays: STEEL_DECAYS,
    upper_losses: STEEL_UPPER_LOSSES,
    corners: STEEL_CORNERS,
    strikes: STEEL_STRIKES,
    stiffness: &[(40, 7e-5)],
    body_lowest: 190.0,
    body_highest: 5100.0,
    loss_ramp: 4.0,
    spread_width: 0.5,
    scatter: 250.0,
    treble_losses: STEEL_TREBLE_LOSSES,
    treble_from: 800.0,
    softening: 12.0,
};

/// Decay times in s of the fundamental: −5 dB/s at E2, −12 to −13 from E4
/// to E5 as recorded, −17 at C6. Faster, the treble rang out like a piano.
const STEEL_DECAYS: &Curve = &[(40, 1.64), (52, 0.87), (64, 0.7), (76, 0.65), (84, 0.5)];

/// Loss per s towards which higher partials decay: about −30 dB/s up to
/// C5, then faster, −42 dB/s at C6, as recorded; slower, the treble rang
/// like a piano. Partial n gets there by 1 − e^(−(n − 1) / 4).
const STEEL_UPPER_LOSSES: &Curve = &[(40, 3.5), (72, 3.8), (84, 4.8)];

/// Partials above this multiple of the fundamental are softened, as by
/// the width of a finger, by 12 dB an octave. From E4 up fitted to
/// Shinyguitar. Below, fitted the low notes lacked 6–16 dB of presence
/// (1–5 kHz) against it and sounded dull; these close about half of that,
/// 5–8 dB remain, so the pluck stays gentle rather than as intense as the
/// recording. Below E2 held at about 540 Hz, for drop tunings:
/// Shinyguitar's D♭2 is as bright as its G♭2, the open E2 darker than
/// both.
const STEEL_CORNERS: &Curve = &[(37, 8.0), (40, 6.5), (50, 11.0), (64, 9.2), (84, 12.0)];

/// Loss per s more per kHz above 800 Hz under a fingertip. Shinyguitar's
/// partials from 1 to 8 kHz start bright and die at −100 to −210 dB/s
/// from E2 to C3, the model's before at −30, so their treble rang on over
/// the low notes. Here about as fast as recorded up to C3, fading out
/// towards C5, as the recorded treble rings longer from A3 on.
const STEEL_TREBLE_LOSSES: &Curve = &[(40, 6.0), (48, 6.0), (57, 2.5), (66, 0.5), (76, 0.01)];

/// Strike point as a share of the string, spread from half to one and a
/// half times this. Open bass strings are plucked about a sixth along;
/// fretted higher notes are shorter, so the same hand plucks relatively
/// further in. Further in, the bass partials 3–6 filled in and the low
/// notes sounded dull; Shinyguitar has them 20–27 dB below its loudest at
/// E2.
const STEEL_STRIKES: &Curve = &[(40, 0.17), (64, 0.3)];

/// The nylon-string guitar's strings, fitted to the classical guitar of
/// the Philharmonia Orchestra's sound samples (single notes forte and
/// piano, E2 to C6) on two thirds of the notes, as smooth curves over the
/// range as for steel: darker than steel from the second partial on, the
/// treble dying sooner. Checked against the guitar of the University of
/// Iowa Electronic Music Studios' Musical Instrument Samples, a Raimundo
/// 118. The values are fitted to those recordings; the recordings
/// themselves are not part of chiff.
const NYLON_STRINGS: PluckedModel = PluckedModel {
    decays: NYLON_DECAYS,
    upper_losses: NYLON_UPPER_LOSSES,
    corners: NYLON_CORNERS,
    strikes: NYLON_STRIKES,
    stiffness: NYLON_STIFFNESS,
    body_lowest: 165.0,
    body_highest: 9100.0,
    loss_ramp: 4.0,
    spread_width: 0.5,
    scatter: 250.0,
    treble_losses: NYLON_TREBLE_LOSSES,
    treble_from: 800.0,
    softening: 8.2,
};

/// Decay times in s of the fundamental: recorded −5 dB/s at E2, −14 at
/// E4 and −77 at C6; the treble rings out far sooner than on steel.
const NYLON_DECAYS: &Curve = &[(40, 1.74), (52, 0.99), (64, 0.55), (76, 0.28), (84, 0.13)];

/// Loss per s towards which higher partials decay.
const NYLON_UPPER_LOSSES: &Curve = &[(40, 1.2), (64, 4.0), (84, 14.0)];

/// Partials above this multiple of the fundamental are softened, by 8.2
/// dB an octave: the second partial of E4 lies 9 (Philharmonia) to 16
/// (Iowa) dB below the first.
const NYLON_CORNERS: &Curve = &[(40, 3.8), (52, 2.9), (64, 2.3), (84, 2.0)];

/// Strike point as a share of the string, see [`STEEL_STRIKES`].
const NYLON_STRIKES: &Curve = &[(40, 0.13), (64, 0.4)];

/// Inharmonicity: the thick nylon bass strings are less stiff than steel,
/// the thin treble strings stiffer.
const NYLON_STIFFNESS: &Curve = &[(40, 1.3e-5), (64, 6e-5), (84, 2.8e-4)];

/// Loss per s more per kHz above 800 Hz under a fingertip.
const NYLON_TREBLE_LOSSES: &Curve = &[(40, 0.17), (64, 0.65)];

#[cfg(test)]
mod tests {
    use crate::fixtures::{BIT_EXACT, double, fields, int, sound_miss};
    use crate::{
        Error, Guitar, GuitarAttack, GuitarStrings, Instrument, Micros, Note, Renderer, Sound,
    };

    const GUITAR: &str = include_str!("../../../fixtures/guitar.txt");

    fn guitar(strings: &str, attack: &str) -> Instrument {
        let guitar = Guitar::default().strings(match strings {
            "steel" => GuitarStrings::Steel,
            "nylon" => GuitarStrings::Nylon,
            other => panic!("unknown strings {other}"),
        });
        Instrument::Guitar(match attack {
            "pick" => guitar.attack(GuitarAttack::Pick),
            "finger" => guitar.attack(GuitarAttack::Finger),
            "-" => guitar,
            other => panic!("unknown attack {other}"),
        })
    }

    /// The sound of a fixture line and where its samples start.
    fn sound_of(line: &[&str]) -> Option<(u32, Sound, usize)> {
        if line[0] != "note" {
            return None;
        }
        let rate = int(line[1]) as u32;
        let note = Note::new(
            guitar(line[2], line[3]),
            double(line[4]),
            Micros(int(line[5])),
        );
        Some((rate, Sound::Note(note.seed(int(line[6]) as u64)), 7))
    }

    /// Bit for bit against Tontreffer on the fixtures' platform (named in
    /// their header); elsewhere the lines stored in full within 2^-20.
    #[test]
    fn sounds_as_dart() {
        let mut checked = 0;
        let mut misses = Vec::new();
        for line in fields(GUITAR) {
            let Some((rate, sound, at)) = sound_of(&line) else {
                continue;
            };
            if !BIT_EXACT && line[at] != "full" {
                continue;
            }
            let got = Renderer::new(rate).unwrap().render(&sound).unwrap().samples;
            if let Some(miss) = sound_miss(&got, line[at], &line[at + 1..]) {
                misses.push(format!("{}: {miss}", line[..at].join(" ")));
            }
            checked += 1;
        }
        assert!(misses.is_empty(), "{}", misses.join("\n"));
        assert_eq!(checked, if BIT_EXACT { 242 } else { 107 });
    }

    #[test]
    fn refuses_or_renders_every_pitch_around_its_limit() {
        let rates = (8_000..=192_000)
            .step_by(4_001)
            .chain([8_034, 22_032, 44_064, 44_100, 48_000, 96_911, 192_000]);
        for strings in ["steel", "nylon"] {
            for rate in rates.clone() {
                let mut renderer = Renderer::new(rate).unwrap();
                let limit = super::pitch_limit(rate);
                for hz in [f64::next_down(limit), limit, f64::next_up(limit)] {
                    let note = Sound::Note(Note::new(guitar(strings, "-"), hz, Micros(20_000)));
                    match renderer.render(&note) {
                        Ok(_) => assert!(hz < limit, "{strings} {rate}"),
                        Err(error) => {
                            let at = None;
                            assert_eq!(error, Error::InvalidPitch { hz, at }, "{strings} {rate}")
                        }
                    }
                }
            }
        }
    }
}
