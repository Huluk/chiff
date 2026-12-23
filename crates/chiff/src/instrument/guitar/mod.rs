//! The guitar: Tontreffer's `synth/guitar.dart`, steel or nylon strings
//! plucked by a pick or a fingertip, alone or strummed in a chord, at
//! note loudness.

use crate::instrument::{Guitar, GuitarAttack, GuitarStrings};
use crate::random::{Random, seed_for};
use crate::renderer::Scratch;
use crate::signal::from_db;
use crate::sound::{Direction, pitch_order};
use crate::synth::curve::Curve;
use crate::synth::loudness::with_note_loudness;
use crate::synth::modal_string::HIGHEST_PARTIAL;
use crate::synth::plucked::{
    Excitation, FingerPluck, PickPluck, PluckedModel, PluckedNote, keeps_a_partial,
    synthesize_plucked_seeded,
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

/// Appends the note at `hz` played alone on `guitar`, `length` long, with
/// `emphasis`, of `seed`, to `out` at `rate`; returns how many samples it appended. A
/// pick pushes the string aside for [`PICK_PUSH`] before it lets go.
#[allow(clippy::too_many_arguments)]
pub(crate) fn render_note(
    guitar: &Guitar,
    hz: f64,
    length: Micros,
    emphasis: f64,
    seed: u64,
    rate: u32,
    scratch: &mut Scratch,
    out: &mut Vec<f32>,
) -> usize {
    let kind = kind(guitar);
    let string = match guitar.attack.unwrap_or(GuitarAttack::Finger) {
        GuitarAttack::Pick => PluckedNote {
            frequency: hz,
            start: PICK_PUSH,
            excitation: Excitation::Pick(kind.pick),
            emphasis,
        },
        GuitarAttack::Finger => PluckedNote {
            frequency: hz,
            start: Micros(0),
            excitation: Excitation::Finger(FINGER),
            emphasis,
        },
    };
    render(kind, &[string], length, seed, rate, scratch, out)
}

/// Appends the strum of the strings at `hz` on `guitar`, each starting
/// at its offset in `starts`, `length` long from the first, of `seed`,
/// to `out` at `rate`; the strings equal in pitch to the one at
/// `accent`'s index, if given, set going `boost_db` stronger, each string
/// with its `emphasis`, 0 where none is given. Returns how many samples it
/// appended.
#[allow(clippy::too_many_arguments)]
pub(crate) fn render_chord(
    guitar: &Guitar,
    hz: &[f64],
    starts: &[Micros],
    accent: Option<(usize, f64)>,
    emphasis: &[f64],
    length: Micros,
    seed: u64,
    rate: u32,
    scratch: &mut Scratch,
    out: &mut Vec<f32>,
) -> usize {
    let kind = kind(guitar);
    let attack = chord_attack(guitar, kind);
    let mut order = pitch_order(hz);
    // parity: 15
    order.sort_by_key(|&i| starts[i]);
    let strings: Vec<PluckedNote<Excitation>> = order
        .into_iter()
        .map(|i| {
            let gain = match accent {
                // parity: 13
                Some((index, boost_db)) if hz[i] == hz[index] => from_db(boost_db),
                _ => 1.0,
            };
            PluckedNote {
                frequency: hz[i],
                start: starts[i],
                excitation: strummed(kind, attack, gain),
                emphasis: emphasis.get(i).copied().unwrap_or(0.0),
            }
        })
        .collect();
    render(kind, &strings, length, seed, rate, scratch, out)
}

/// When each string at `hz` starts as `guitar` strums them in
/// `direction` with `seed`, one per string in the order of `hz`: rising
/// from the lowest, falling from the highest, each after the one before
/// by [`gap_after`] it.
pub(crate) fn natural_offsets(
    guitar: &Guitar,
    hz: &[f64],
    direction: Direction,
    seed: u64,
) -> Vec<Micros> {
    let kind = kind(guitar);
    let attack = chord_attack(guitar, kind);
    let order = pitch_order(hz);
    let count = hz.len();
    let mut offsets = vec![Micros(0); count];
    let mut ms: f64 = 0.0;
    for i in 0..count {
        let string = match direction {
            Direction::Rising => i,
            Direction::Falling => count - 1 - i,
        };
        offsets[order[string]] = Micros((1000.0 * ms).round() as i64);
        ms += gap_after(attack, i + 1, string, seed);
    }
    offsets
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

/// The attack `guitar` strums with: its own, else the strings' chord
/// attack.
fn chord_attack(guitar: &Guitar, kind: &Kind) -> GuitarAttack {
    guitar.attack.unwrap_or(kind.chord_attack)
}

fn render(
    kind: &Kind,
    strings: &[PluckedNote<Excitation>],
    length: Micros,
    seed: u64,
    rate: u32,
    scratch: &mut Scratch,
    out: &mut Vec<f32>,
) -> usize {
    let start = out.len();
    synthesize_plucked_seeded(strings, rate, kind.strings, length, seed, out);
    with_note_loudness(&mut out[start..], rate, &mut scratch.values);
    out.len() - start
}

/// How `attack` sets a string of a strum going, with `gain`: a pick as
/// on a note alone; a thumb brushing across the strings, a little softer
/// than a fingertip plucking a note alone, see [`THUMB_TOUCH`].
fn strummed(kind: &Kind, attack: GuitarAttack, gain: f64) -> Excitation {
    match attack {
        GuitarAttack::Pick => Excitation::Pick(PickPluck { gain, ..kind.pick }),
        GuitarAttack::Finger => Excitation::Finger(FingerPluck {
            touch: THUMB_TOUCH,
            release: THUMB_RELEASE,
            gain,
            ..FINGER
        }),
    }
}

/// The time in ms from the `string`th string, low to high, to the next in
/// a strum with `attack` and `seed`, the `count`th string so far: a
/// pick's fixed, a thumb's drawn for the seed and the string's place.
fn gap_after(attack: GuitarAttack, count: usize, string: usize, seed: u64) -> f64 {
    match attack {
        GuitarAttack::Pick => STRUM_GAPS[count.min(STRUM_GAPS.len()) - 1],
        // parity: 14
        GuitarAttack::Finger => {
            let drawn = Random::new(seed_for(string as i64, seed as i64)).next_double();
            THUMB_GAP * (1.0 + THUMB_UNEVENNESS * (2.0 * drawn - 1.0))
        }
    }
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

/// Time the thumb rests on each string of a strum before it slips off,
/// shorter than a fingertip on a string alone, as the hand keeps moving.
const THUMB_TOUCH: Micros = Micros(6000);

/// Time a string takes to slip off the thumb, its flesh softer than a
/// fingertip's.
const THUMB_RELEASE: Micros = Micros(2000);

/// Time from one string to the next as a pick sweeps across them, from the
/// first pair on: 13 ms at first, 7 ms in the end, the hand still speeding
/// up; the sixth string sounds 48 ms after the first. Medians of 46
/// recorded chords of four to six strings, whose gaps range from 6 to 16
/// ms.
const STRUM_GAPS: [f64; 5] = [13.0, 11.0, 9.0, 8.0, 7.0];

/// Time in ms from one string to the next as a thumb brushes across them:
/// a steady base pace, where a pick speeds up from 13 ms to 7 (see
/// [`STRUM_GAPS`]), the sixth string sounding about 100 ms after the
/// first; each gap is drawn up to [`THUMB_UNEVENNESS`] longer or shorter,
/// as a hand is never quite even. A guess by ear: no recording of a strum
/// with the fingers was at hand.
const THUMB_GAP: f64 = 20.0;

/// How much each gap of [`THUMB_GAP`] varies, as a share of it.
const THUMB_UNEVENNESS: f64 = 0.2;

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
        Accent, Chord, Direction, Error, Guitar, GuitarAttack, GuitarStrings, Instrument, Micros,
        Note, Renderer, Sound, Spread,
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

    fn direction(field: &str) -> Direction {
        match field {
            "rising" => Direction::Rising,
            "falling" => Direction::Falling,
            other => panic!("unknown direction {other}"),
        }
    }

    fn list<T>(field: &str, item: impl Fn(&str) -> T) -> Vec<T> {
        if field == "-" {
            return Vec::new();
        }
        field.split(',').map(item).collect()
    }

    /// The sound of a fixture line and where its samples start, of seed 0:
    /// Tontreffer's guitar has no seed, whatever seed the line names.
    fn sound_of(line: &[&str]) -> Option<(u32, Sound, usize)> {
        if line[0] == "offsets" {
            return None;
        }
        let rate = int(line[1]) as u32;
        let sound = match line[0] {
            "note" => {
                let note = Note::new(
                    guitar(line[2], line[3]),
                    double(line[4]),
                    Micros(int(line[5])),
                );
                return Some((rate, Sound::Note(note), 7));
            }
            "chord" => {
                let hz = list(line[10], double);
                let mut chord = Chord::new(guitar(line[2], line[3]), hz, Micros(int(line[4])))
                    .direction(direction(line[6]));
                if line[7] != "-" {
                    chord = chord.accent(Accent::new(int(line[7]) as usize, double(line[8])));
                }
                if line[9] != "natural" {
                    chord = chord.spread(Spread::Offsets(list(line[9], |o| Micros(int(o)))));
                }
                Sound::Chord(chord)
            }
            _ => return None,
        };
        Some((rate, sound, 11))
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
        assert_eq!(checked, if BIT_EXACT { 283 } else { 115 });
    }

    #[test]
    fn strums_naturally_as_dart() {
        let mut checked = 0;
        for line in fields(GUITAR).filter(|line| line[0] == "offsets") {
            let hz = list(line[4], double);
            let want = list(line[5], |o| Micros(int(o)));
            let got = Chord::natural_offsets(&guitar(line[1], line[2]), &hz, direction(line[3]), 0);
            assert_eq!(got, Ok(want), "{}", line.join(" "));
            checked += 1;
        }
        assert_eq!(checked, 72);
    }

    #[test]
    fn plucks_a_note_with_a_finger_and_strums_as_the_strings_choose() {
        let mut renderer = Renderer::new(44_100).unwrap();
        let hz = vec![98.0, 146.83, 196.0];
        for (strings, strum) in [("steel", "pick"), ("nylon", "finger")] {
            let note =
                |attack| Sound::Note(Note::new(guitar(strings, attack), 196.0, Micros(200_000)));
            let chord = |attack| {
                Sound::Chord(Chord::new(
                    guitar(strings, attack),
                    hz.clone(),
                    Micros(200_000),
                ))
            };
            for (default, explicit) in [(note("-"), note("finger")), (chord("-"), chord(strum))] {
                let want = renderer.render(&explicit).unwrap().samples;
                assert_eq!(
                    renderer.render(&default).unwrap().samples,
                    want,
                    "{strings}"
                );
            }
        }
    }

    fn rms(samples: &[f32]) -> f64 {
        let sum: f64 = samples.iter().map(|&s| f64::from(s) * f64::from(s)).sum();
        (sum / samples.len() as f64).sqrt()
    }

    #[test]
    fn varies_with_the_seed_within_the_same_bounds() {
        let mut renderer = Renderer::new(44_100).unwrap();
        let hz = vec![82.41, 110.0, 146.83, 196.0, 246.94, 329.63];
        for (strings, attack) in [("steel", "pick"), ("nylon", "finger")] {
            let instrument = guitar(strings, attack);
            let note = Note::new(instrument.clone(), 196.0, Micros(300_000));
            let chord = Chord::new(instrument.clone(), hz.clone(), Micros(400_000));
            let offsets =
                |seed| Chord::natural_offsets(&instrument, &hz, Direction::Rising, seed).unwrap();
            for seed in [7, u64::MAX] {
                for (zero, other) in [
                    (
                        Sound::Note(note.clone()),
                        Sound::Note(note.clone().seed(seed)),
                    ),
                    (
                        Sound::Chord(chord.clone()),
                        Sound::Chord(chord.clone().seed(seed)),
                    ),
                ] {
                    let zero = renderer.render(&zero).unwrap().samples;
                    let got = renderer.render(&other).unwrap().samples;
                    assert_eq!(renderer.render(&other).unwrap().samples, got);
                    assert_eq!(got.len(), zero.len());
                    assert_ne!(got, zero);
                    let db = 20.0 * (rms(&got) / rms(&zero)).log10();
                    assert!(db.abs() < 0.1, "{strings} {attack} {seed}: {db} dB");
                }
                let (zero, got) = (offsets(0), offsets(seed));
                assert_eq!(got, offsets(seed));
                if attack == "pick" {
                    assert_eq!(got, zero);
                    continue;
                }
                assert_ne!(got, zero);
                for pair in got.windows(2) {
                    let gap = pair[1].0 - pair[0].0;
                    assert!((15_999..=24_001).contains(&gap), "{seed}: {got:?}");
                }
            }
        }
    }

    #[test]
    fn refuses_or_renders_every_pitch_around_its_limit() {
        for strings in ["steel", "nylon"] {
            for rate in [8_000, 32_000, 44_100, 96_911, 192_000] {
                let mut renderer = Renderer::new(rate).unwrap();
                let limit = super::pitch_limit(rate);
                for hz in [f64::next_down(limit), limit, f64::next_up(limit)] {
                    let note = Sound::Note(Note::new(guitar(strings, "-"), hz, Micros(20_000)));
                    let chord = Sound::Chord(Chord::new(
                        guitar(strings, "-"),
                        vec![220.0, hz],
                        Micros(50_000),
                    ));
                    for (sound, at) in [(note, None), (chord, Some(1))] {
                        let want = if hz < limit {
                            Ok(())
                        } else {
                            Err(Error::InvalidPitch { hz, at })
                        };
                        let got = renderer.render(&sound).map(|_| ());
                        assert_eq!(got, want, "{strings} {rate} {hz}");
                    }
                }
            }
        }
    }
}
