//! A melody of the cello: in passages, each a clip.

use crate::instrument::cello::together::Stop;
use crate::instrument::cello::{LONGEST_BOW, SLUR_LIMIT, TURN, passage};
use crate::instrument::{Cello, Instrument};
use crate::plan::clip::Clip;
use crate::plan::legato::{Legato, LegatoKind, Step, StepNote};
use crate::plan::melody::{LetGo, MelodyEvent, Placed};
use crate::plan::placement::{Glide, Placement, Skip};
use crate::sound::{Join, Onset};
use crate::time::{Micros, sample_at, samples_for};

/// How long the level takes to a note of another gain than the one before: as
/// long as the string swings on where the bow turns.
const REACHED: Micros = Micros(35_000);

/// A note that turns the bow, as one does that repeats the pitch before.
pub(crate) const TURNED: Join = Join::Onset(Onset::Tongued {
    attack_fraction: TURN,
});

/// A melody bowed on `cello`: `notes`, in order, as `synth::run` joins them, but the
/// notes of an ornament on one bow and none longer than [`LONGEST_BOW`] that need
/// not be. It is phrased as a whole and rendered in passages. Past the last note
/// the string and the wood ring on; without `closes` it fades out up to its end
/// over `fade`.
pub(crate) fn bowed(cello: &Cello, notes: &[MelodyEvent], line: &Line) -> Vec<Placed> {
    placed(cello, notes, joins(notes), &[], line)
}

/// How a track's line is placed: whether the last note `closes` by itself or fades out
/// over `fade`, the track's linear gain and the sample rate.
pub(crate) struct Line {
    pub(crate) closes: bool,
    pub(crate) fade: Micros,
    pub(crate) track_gain: f64,
    pub(crate) rate: u32,
}

/// `notes` bowed with these `joins`: a melody, or the line of a harmony with the
/// `stops` of each note.
pub(crate) fn placed(
    cello: &Cello,
    notes: &[MelodyEvent],
    joins: Vec<Join>,
    stops: &[Vec<Stop>],
    line: &Line,
) -> Vec<Placed> {
    let &Line {
        closes,
        fade,
        track_gain,
        rate,
    } = line;
    let Some(last) = notes.last() else {
        return Vec::new();
    };
    let instrument = Instrument::Cello(cello.clone());
    let mut steps = Vec::with_capacity(notes.len());
    let mut end = notes[0].start;
    for (note, join) in notes.iter().zip(joins) {
        if note.start > end {
            steps.push(Step::Rest(Micros(note.start.0 - end.0)));
        }
        steps.push(Step::Note(StepNote {
            hz: note.hz,
            length: note.length,
            join,
            phone: None,
        }));
        end = note.end();
    }
    let written: Vec<f64> = notes.iter().map(|note| note.written).collect();
    let seed = notes[0].seed;
    let gain = |note: &MelodyEvent| note.gain * note.accent;
    let mut placed = Vec::new();
    for played in passage::passages(cello, &steps, stops, &written, seed as i64, rate) {
        let melody = Legato {
            instrument: instrument.clone(),
            steps: steps[played.steps].to_vec(),
            seed: seed.wrapping_add(played.first as u64),
            kind: LegatoKind::Bowed(played.passage.clone()),
        };
        let (from, _) = passage::extent(cello, &melody, &played.passage, rate);
        let clip = Clip::legato(melody, rate);
        let own = &notes[played.first..played.first + played.count];
        let begins = notes[played.first.saturating_sub(1)].start;
        let at = sample_at(begins, rate).saturating_add_signed(from);
        let since = |time: Micros| sample_at(time, rate).saturating_sub(at);
        let glides = own
            .windows(2)
            .filter(|pair| gain(&pair[1]) != gain(&pair[0]))
            .map(|pair| Glide {
                at: since(pair[1].start) as i64,
                over: samples_for(REACHED.min(pair[1].length), rate) as usize,
                to: gain(&pair[1]),
            })
            .collect();
        let ends = own.last().expect("a note of a passage");
        let mut count = clip.samples();
        let mut fade_out = 0;
        if !closes {
            count = count.min(since(last.end()) as usize);
            if ends.start == last.start {
                fade_out = count.min(samples_for(fade, rate) as usize);
            }
        }
        placed.push(Placed {
            placement: Placement {
                clip: 0,
                at,
                skip: Skip::At(0),
                count,
                gain: track_gain,
                level: gain(&own[0]),
                glides,
                fade_out,
                goes_on: None,
                release: false,
            },
            clip,
            then: None,
            let_go: Some(LetGo {
                key: ends.key,
                held: since(ends.end()) as usize,
            }),
        });
    }
    placed.retain(|p| p.placement.count > 0);
    placed
}

/// Whether the bow turns from `before` to `note`, joined so, one right after the other.
pub(crate) fn turns(before: &MelodyEvent, note: &MelodyEvent, join: Join) -> bool {
    let short = before.length < SLUR_LIMIT || note.length < SLUR_LIMIT;
    match join {
        Join::Slur => false,
        Join::Onset(_) => true,
        Join::Auto => before.hz == note.hz || !short,
    }
}

/// How each of `notes` follows the one before.
pub(crate) fn joins(notes: &[MelodyEvent]) -> Vec<Join> {
    let mut joins: Vec<Join> = notes.iter().map(|note| note.join).collect();
    // The first note of the bow, and which after it are slurred only for being
    // short.
    let mut bow = 0;
    let mut short = vec![false; notes.len()];
    for k in 1..notes.len() {
        let (before, note) = (&notes[k - 1], &notes[k]);
        let follows = before.end() == note.start && before.hz != note.hz;
        let slurred = note.join == Join::Slur;
        if !slurred && (note.join != Join::Auto || !follows) {
            bow = k;
            continue;
        }
        let long = |length: Micros| length >= SLUR_LIMIT;
        if slurred || before.goes_on {
            joins[k] = Join::Slur;
        } else if long(note.length) && long(before.counts_as) {
            // Also where the last note of an ornament is short.
            joins[k] = if long(before.length) {
                Join::Auto
            } else {
                TURNED
            };
            bow = k;
            continue;
        } else {
            short[k] = true;
        }
        if note.end().0 - notes[bow].start.0 <= LONGEST_BOW.0 {
            continue;
        }
        let half = Micros(notes[bow].start.0 + LONGEST_BOW.0 / 2);
        let strength = |k: usize| notes[k].weight.unwrap_or(0.0);
        let turns = (bow + 1..=k)
            .filter(|&k| short[k] && notes[k].start >= half)
            .max_by(|&a, &b| strength(a).total_cmp(&strength(b)));
        if let Some(turns) = turns {
            joins[turns] = TURNED;
            bow = turns;
        }
    }
    joins
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Notes each a key, a length in ms and a weight, one right after another.
    fn melody(notes: &[(u8, i64, f64)]) -> Vec<MelodyEvent> {
        let mut at = 0;
        let event = |&(key, length, weight): &(u8, i64, f64)| {
            let start = Micros::from_millis(at);
            at += length;
            MelodyEvent {
                at: 0,
                hz: f64::from(key),
                written: f64::from(key),
                key,
                start,
                length: Micros::from_millis(length),
                join: Join::Auto,
                phone: None,
                seed: 0,
                emphasis: 0.0,
                palm: crate::PalmMute::OFF,
                swell: crate::Swell::OPEN,
                goes_on: false,
                counts_as: Micros::from_millis(length),
                gain: 1.0,
                accent: 1.0,
                weight: Some(weight),
            }
        };
        notes.iter().map(event).collect()
    }

    /// Where the bow turns by the rule for long bows.
    fn turned(notes: &[MelodyEvent]) -> Vec<usize> {
        let joins = joins(notes);
        (0..notes.len()).filter(|&k| joins[k] == TURNED).collect()
    }

    #[test]
    fn turns_the_bow_on_a_strong_note_of_a_quick_passage() {
        // Bars of 8 notes of 150 ms: 1.2 s.
        let notes: Vec<_> = (0..32)
            .map(|k| (60 + k % 5, 150, if k % 8 == 0 { 1.0 } else { 0.15 }))
            .collect();
        assert_eq!(turned(&melody(&notes)), [8, 16, 24]);
        // Without strong notes as late as may be.
        let even: Vec<_> = notes.iter().map(|&(key, ms, _)| (key, ms, 0.3)).collect();
        assert_eq!(turned(&melody(&even)), [13, 26]);
        // A short passage, and a long note after a short one, stay on one bow.
        assert_eq!(turned(&melody(&notes[..13])), []);
        assert_eq!(turned(&melody(&[(60, 100, 0.3), (62, 4_000, 1.0)])), []);
    }

    #[test]
    fn slurs_on_one_bow_where_asked() {
        // Notes of 150 ms, the bow turned but where a slur is asked for.
        let mut notes = melody(&[(60, 150, 0.3), (62, 150, 0.3)].repeat(16));
        assert_eq!(turned(&notes), [13, 26]);
        notes[13].join = Join::Slur;
        assert_eq!(turned(&notes), [12, 25]);
        // Long ones, all on the bow.
        let mut long = melody(&[(60, 900, 0.3), (62, 900, 0.3), (64, 900, 0.3)]);
        for note in &mut long[1..] {
            note.join = Join::Slur;
        }
        assert_eq!(joins(&long), [Join::Auto, Join::Slur, Join::Slur]);
    }

    #[test]
    fn keeps_an_ornament_on_one_bow() {
        let mut notes = melody(&[(60, 500, 1.0), (62, 1_500, 0.3), (60, 1_500, 0.3)]);
        notes.extend(melody(&[(62, 100, 0.3), (64, 500, 0.3)]));
        for note in &mut notes[3..] {
            note.start.0 += 3_500_000;
        }
        for note in &mut notes[1..3] {
            note.goes_on = true;
        }
        // The last of an ornament on a note of 3.1 s.
        notes[3].counts_as = Micros::from_millis(3_100);
        let slur = Join::Slur;
        assert_eq!(joins(&notes), [Join::Auto, Join::Auto, slur, slur, TURNED]);
    }
}
