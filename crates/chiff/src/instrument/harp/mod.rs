//! The concert harp: Tontreffer's `synth/harp.dart`, a string plucked by
//! a fingertip, alone or rolled in a chord, at note loudness.

use crate::renderer::Scratch;
use crate::signal::from_db;
use crate::sound::{Direction, pitch_order};
use crate::synth::curve::{Curve, duration_at};
use crate::synth::loudness::with_note_loudness;
use crate::synth::modal_string::HIGHEST_PARTIAL;
use crate::synth::plucked::{
    FingerPluck, PluckedModel, PluckedNote, keeps_a_partial, synthesize_plucked,
};
use crate::synth::render_rate;
use crate::time::Micros;

/// The lowest pitch the harp cannot render at `rate`: its string keeps no
/// partial at or above [`HIGHEST_PARTIAL`] of the rate it renders at
/// ([`render_rate`]).
pub(crate) fn pitch_limit(rate: u32) -> f64 {
    HIGHEST_PARTIAL * f64::from(render_rate(rate))
}

/// Whether the harp renders `hz` at `rate`: below [`pitch_limit`], with
/// its string's first partial below it too, as the string counts it.
pub(crate) fn renders(hz: f64, rate: u32) -> bool {
    (1.0..pitch_limit(rate)).contains(&hz) && keeps_a_partial(hz, rate, &HARP_STRINGS)
}

/// Appends the harp's string at `hz`, `length` long, plucked with
/// `emphasis`, to `out` at `rate`; returns how many samples it appended.
pub(crate) fn render_note(
    hz: f64,
    length: Micros,
    emphasis: f64,
    rate: u32,
    scratch: &mut Scratch,
    out: &mut Vec<f32>,
) -> usize {
    render(
        &[string(hz, Micros(0), 1.0, emphasis)],
        length,
        rate,
        scratch,
        out,
    )
}

/// Appends the chord of the strings at `hz`, each starting at its offset
/// in `starts`, `length` long from the first, to `out` at `rate`; the
/// strings equal in pitch to the one at `accent`'s index, if given,
/// plucked `boost_db` stronger, each string with its `emphasis`, 0 where
/// none is given.
/// The strings sound in pitch order, whatever the order of `hz`.
/// Returns how many samples it appended.
#[allow(clippy::too_many_arguments)]
pub(crate) fn render_chord(
    hz: &[f64],
    starts: &[Micros],
    accent: Option<(usize, f64)>,
    emphasis: &[f64],
    length: Micros,
    rate: u32,
    scratch: &mut Scratch,
    out: &mut Vec<f32>,
) -> usize {
    let strings: Vec<PluckedNote> = pitch_order(hz)
        .into_iter()
        .map(|i| {
            let gain = match accent {
                // parity: 13
                Some((index, boost_db)) if hz[i] == hz[index] => from_db(boost_db),
                _ => 1.0,
            };
            let emphasis = emphasis.get(i).copied().unwrap_or(0.0);
            string(hz[i], starts[i], gain, emphasis)
        })
        .collect();
    render(&strings, length, rate, scratch, out)
}

/// When each string at `hz` starts as a harpist rolls them in
/// `direction`, one per string in the order of `hz`, each timed by its
/// place in pitch order: one finger after another, [`ROLL_GAP`] apart,
/// each early or late by [`ROLL_UNEVENNESS`] at its place in the roll.
/// Falling, the highest string takes the first place.
pub(crate) fn natural_offsets(hz: &[f64], direction: Direction) -> Vec<Micros> {
    // parity: 11
    let count = hz.len();
    let at = |place: usize| {
        let uneven = ROLL_UNEVENNESS[place % ROLL_UNEVENNESS.len()];
        Micros(place as i64 * ROLL_GAP.0 + uneven * 1000)
    };
    let places: Vec<Micros> = (0..count)
        .map(|i| match direction {
            Direction::Rising => at(i),
            Direction::Falling => at(count - 1 - i),
        })
        .collect();
    let mut offsets = vec![Micros(0); count];
    for (place, i) in pitch_order(hz).into_iter().enumerate() {
        offsets[i] = places[place];
    }
    offsets
}

fn render(
    strings: &[PluckedNote],
    length: Micros,
    rate: u32,
    scratch: &mut Scratch,
    out: &mut Vec<f32>,
) -> usize {
    let start = out.len();
    synthesize_plucked(strings, rate, &HARP_STRINGS, length, out);
    with_note_loudness(&mut out[start..], rate, &mut scratch.values);
    out.len() - start
}

/// The string at `hz` plucked at `start` by a fingertip with `gain`: it
/// slips off the finger over [`HARP_RELEASES`], after its touch rustles
/// 30 dB below it, as the recordings rustle 25–30 dB below their loudest
/// before the note sets in.
fn string(hz: f64, start: Micros, gain: f64, emphasis: f64) -> PluckedNote {
    PluckedNote {
        frequency: hz,
        start,
        excitation: FingerPluck {
            touch: Micros(15_000),
            release: duration_at(HARP_RELEASES, hz),
            touch_level: 30.0,
            gain,
        },
        emphasis,
    }
}

/// Time from one string to the next as a harpist rolls a chord upwards. A
/// guess: no recording of rolled chords was found to measure. A finger
/// plucks each string, slower than a pick sweeps across a guitar's (7–13
/// ms), so a chord of five notes takes about 0.14 s.
const ROLL_GAP: Micros = Micros(35_000);

/// How many ms each string of a roll comes early or late, by its place, so
/// that the roll does not sound mechanical.
const ROLL_UNEVENNESS: [i64; 8] = [0, 4, -3, 5, -2, 3, -4, 2];

/// Time in ms the string takes to slip off the fingertip, a raised cosine:
/// the recordings rise from 10 to 90 % in 25 ms at D2, 8 at G3 and 2 at C5.
const HARP_RELEASES: &Curve = &[(38, 42.0), (55, 14.0), (72, 3.0)];

/// Strings of a concert harp, fitted to the one of VCSL (Versilian
/// Studios, CC0), E1–F7 in thirds, mf: plucked near their middle, so the
/// even partials stay weak, and soft under the fingertip; the wound bass
/// strings ring long and less steadily, from A2 up gut and nylon ring ever
/// shorter. Smoothed over the range, as the bass strings vary from note to
/// note.
const HARP_STRINGS: PluckedModel = PluckedModel {
    decays: HARP_DECAYS,
    upper_losses: HARP_UPPER_LOSSES,
    corners: HARP_CORNERS,
    strikes: HARP_STRIKES,
    stiffness: HARP_STIFFNESS,
    body_lowest: 83.0,
    body_highest: 3290.0,
    loss_ramp: 2.0,
    spread_width: 0.1,
    scatter: 250.0,
    treble_losses: HARP_TREBLE_LOSSES,
    treble_from: 800.0,
    softening: 10.0,
};

/// Decay times in s of the fundamental: about −2.5 dB/s at E1, −5 at C3,
/// −15 from E4 to C5, then faster, −35 from E5 to F6, −55 at A6 and −85 at
/// F7, over the first 0.8 s as recorded. High notes decay fast at first and
/// slower later: over 1.5 s E5 and G5 measure only −15.
const HARP_DECAYS: &Curve = &[
    (28, 3.5),
    (40, 2.9),
    (48, 1.7),
    (55, 1.1),
    (60, 0.75),
    (64, 0.56),
    (70, 0.5),
    (76, 0.28),
    (89, 0.235),
    (93, 0.16),
    (98, 0.13),
    (101, 0.1),
];

/// Loss per s towards which higher partials decay: −4 dB/s on the wound
/// strings at E1, −12 at F2, −17 to −23 on gut from A2 to C4, −40 to −60
/// around C5; from B5 up the recorded second partial decays at −70 to
/// −120 dB/s, two to three times as fast as the fundamental, so high notes
/// turn nearly pure within a few tenths of a second. Partial n gets there
/// by 1 − e^(−(n − 1) / 2).
const HARP_UPPER_LOSSES: &Curve = &[
    (28, 0.5),
    (38, 0.9),
    (42, 1.4),
    (46, 2.0),
    (60, 2.6),
    (66, 4.5),
    (72, 6.5),
    (76, 8.0),
    (79, 9.0),
    (83, 14.0),
    (86, 16.0),
    (89, 16.0),
    (93, 24.0),
    (101, 22.0),
];

/// Loss per s more per kHz above 800 Hz. In the recordings from D2 to G3
/// the partials from 1 to 8 kHz start bright and die fast, at about −30
/// dB/s around 1.5 kHz, −120 from 2 to 4 kHz and −200 above, the attack of
/// the pluck; those below 1 kHz ring on at −5 to −15 dB/s. Fading out
/// towards C5, where the upper losses are fitted to the high notes.
const HARP_TREBLE_LOSSES: &Curve = &[(28, 4.0), (60, 4.0), (70, 0.6), (80, 0.01)];

/// Partials above this multiple of the fundamental are softened by the
/// fingertip: from about 700 Hz in the bass to 2–5 kHz at the top.
const HARP_CORNERS: &Curve = &[
    (28, 17.0),
    (41, 11.0),
    (46, 7.0),
    (56, 7.0),
    (60, 4.2),
    (66, 3.3),
    (72, 3.1),
    (78, 2.4),
    (83, 2.6),
    (86, 3.4),
    (89, 2.9),
    (93, 2.0),
    (96, 1.5),
    (101, 1.6),
];

/// Strike point as a share of the string: near the middle from A2 to E5,
/// about 0.4 on the wound strings, where the recorded D2 and F2 lack their
/// fifth partial, and at 0.4 from G♯5 up: at a third the strike would
/// silence the third partial, which the recorded top notes have 18–43 dB
/// below the fundamental.
const HARP_STRIKES: &Curve = &[
    (28, 0.45),
    (38, 0.41),
    (45, 0.48),
    (76, 0.48),
    (80, 0.4),
    (101, 0.4),
];

/// Inharmonicity: about 3·10⁻⁵ on the wound strings up to F2, 2·10⁻⁴ from
/// A2 on gut, rising to 1.5·10⁻³ in the top octave.
const HARP_STIFFNESS: &Curve = &[
    (28, 3e-5),
    (41, 3e-5),
    (45, 2e-4),
    (65, 2.5e-4),
    (80, 4.5e-4),
    (95, 1.5e-3),
    (101, 1.6e-3),
];

#[cfg(test)]
mod tests {
    use crate::fixtures::{BIT_EXACT, double, fields, int, sound_miss};
    use crate::{
        Accent, Chord, Direction, Error, Harp, Instrument, Micros, Note, Renderer, Sound, Spread,
    };

    const HARP: &str = include_str!("../../../fixtures/harp.txt");

    /// The sound of a fixture line and where its samples start.
    fn sound_of(line: &[&str]) -> (u32, Sound, usize) {
        let harp = Instrument::Harp(Harp::default());
        let rate = int(line[1]) as u32;
        let sound = match line[0] {
            "note" => {
                let note = Note::new(harp, double(line[2]), Micros(int(line[3])));
                return (rate, Sound::Note(note.seed(int(line[4]) as u64)), 5);
            }
            "chord" => {
                let hz = line[8].split(',').map(double).collect();
                let mut chord = Chord::new(harp, hz, Micros(int(line[2])))
                    .seed(int(line[3]) as u64)
                    .direction(match line[4] {
                        "rising" => Direction::Rising,
                        "falling" => Direction::Falling,
                        other => panic!("unknown direction {other}"),
                    });
                if line[5] != "-" {
                    chord = chord.accent(Accent::new(int(line[5]) as usize, double(line[6])));
                }
                if line[7] != "natural" {
                    let offsets = line[7].split(',').map(|o| Micros(int(o))).collect();
                    chord = chord.spread(Spread::Offsets(offsets));
                }
                Sound::Chord(chord)
            }
            other => panic!("unknown sound {other}"),
        };
        (rate, sound, 9)
    }

    #[test]
    fn renders_pitches_up_to_its_limit() {
        let harp = || Instrument::Harp(Harp::default());
        for (rate, limit) in [(22_050, 9922.5), (48_000, 10_800.0)] {
            let below = f64::next_down(limit);
            let mut renderer = Renderer::new(rate).unwrap();
            let mut render = |hz: f64| {
                let note = Sound::Note(Note::new(harp(), hz, Micros(20_000)));
                let chord = Sound::Chord(Chord::new(harp(), vec![220.0, hz], Micros(50_000)));
                (renderer.render(&note), renderer.render(&chord))
            };
            let (note, chord) = render(below);
            assert!(note.is_ok() && chord.is_ok(), "{rate}");
            assert_eq!(
                render(limit),
                (
                    Err(Error::InvalidPitch {
                        hz: limit,
                        at: None
                    }),
                    Err(Error::InvalidPitch {
                        hz: limit,
                        at: Some(1)
                    })
                ),
                "{rate}"
            );
        }
    }

    #[test]
    fn refuses_or_renders_every_pitch_around_its_limit() {
        let harp = || Instrument::Harp(Harp::default());
        let rates = (8_000..=192_000)
            .step_by(1_009)
            .chain([8_034, 9_297, 11_016, 22_032, 44_064, 96_911, 192_000]);
        for rate in rates {
            let mut renderer = Renderer::new(rate).unwrap();
            let limit = super::pitch_limit(rate);
            for hz in [f64::next_down(limit), limit, f64::next_up(limit)] {
                let note = Sound::Note(Note::new(harp(), hz, Micros(20_000)));
                let chord = Sound::Chord(Chord::new(harp(), vec![220.0, hz], Micros(50_000)));
                for (sound, at) in [(note, None), (chord, Some(1))] {
                    match renderer.render(&sound) {
                        Ok(_) => {}
                        Err(error) => assert_eq!(error, Error::InvalidPitch { hz, at }, "{rate}"),
                    }
                }
            }
        }
    }

    #[test]
    fn ends_at_its_length() {
        let render = |rate, length| {
            let note = Note::new(Instrument::Harp(Harp::default()), 440.0, Micros(length));
            Renderer::new(rate)
                .unwrap()
                .render(&Sound::Note(note))
                .unwrap()
                .samples
        };
        let held = render(48_000, 500_000);
        assert_eq!(held.len(), 24_000);
        assert_eq!(held.last(), Some(&0.0));
        assert_eq!(render(44_100, 10_000).len(), 440);
    }

    #[test]
    fn renders_a_chord_of_no_pitches_as_silence() {
        let render = |hz: Vec<f64>| {
            let chord = Chord::new(Instrument::Harp(Harp::default()), hz, Micros(10_000));
            Renderer::new(44_100)
                .unwrap()
                .render(&Sound::Chord(chord))
                .unwrap()
                .samples
        };
        let silence = render(vec![]);
        assert_eq!(silence.len(), render(vec![440.0]).len());
        assert!(!silence.is_empty() && silence.iter().all(|&s| s == 0.0));
    }

    #[test]
    fn sounds_any_order_by_pitch() {
        let harp = || Instrument::Harp(Harp::default());
        let ms = |ms: &[i64]| ms.iter().map(|&m| Micros(m * 1000)).collect::<Vec<_>>();
        let render = |hz: &[f64], accent: usize, spread: Spread, direction| {
            let chord = Chord::new(harp(), hz.to_vec(), Micros(200_000))
                .accent(Accent::new(accent, 6.0))
                .spread(spread)
                .direction(direction);
            Renderer::new(44_100)
                .unwrap()
                .render(&Sound::Chord(chord))
                .unwrap()
        };
        let sorted = [220.0, 277.0, 330.0, 440.0];
        let shuffled = [330.0, 220.0, 440.0, 277.0];
        for direction in [Direction::Rising, Direction::Falling] {
            assert_eq!(
                render(&shuffled, 2, Spread::Natural, direction),
                render(&sorted, 3, Spread::Natural, direction),
            );
        }
        assert_eq!(
            render(
                &shuffled,
                0,
                Spread::Offsets(ms(&[30, 0, 5, 60])),
                Direction::Rising
            ),
            render(
                &sorted,
                2,
                Spread::Offsets(ms(&[0, 60, 30, 5])),
                Direction::Rising
            ),
        );
        assert_eq!(
            render(
                &[330.0, 220.0, 330.0],
                0,
                Spread::Offsets(ms(&[0, 10, 20])),
                Direction::Rising
            ),
            render(
                &[220.0, 330.0, 330.0],
                1,
                Spread::Offsets(ms(&[10, 0, 20])),
                Direction::Rising
            ),
        );
    }

    /// Bit for bit against Tontreffer on the fixtures' platform (named in
    /// their header); elsewhere the lines stored in full within 2^-20.
    #[test]
    fn sounds_as_dart() {
        let mut checked = 0;
        let mut misses = Vec::new();
        for line in fields(HARP) {
            let (rate, sound, at) = sound_of(&line);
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
        assert_eq!(checked, if BIT_EXACT { 122 } else { 42 });
    }
}
