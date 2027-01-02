//! A harmony on one cello: each note on a string of its own, up to two at once under
//! one bow, which goes by the line of what moves.

use crate::error::Error;
use crate::instrument::cello::LONGEST_BOW;
use crate::instrument::cello::hand::{self, AT_ONCE};
use crate::instrument::cello::together::Stop;
use crate::instrument::{Capability, Cello, InstrumentKind};
use crate::plan::accent;
use crate::plan::bowed::{self, Line, TURNED};
use crate::plan::harmony::{CHORD_SPAN, CHORD_SPREAD, HarmonyNote, Leading};
use crate::plan::melody::{MelodyEvent, Placed};
use crate::plan::rules::as_timed;
use crate::plan::slurred::TOUCHING;
use crate::signal::from_db;
use crate::sound::Join;
use crate::time::Micros;

/// How far under the note that leads the other string is, in dB: less than in a
/// harmony of other instruments, as one bow presses both.
pub(crate) const UNDER_DB: f64 = 6.0;

/// A note that lasts no longer into the next, in written time, ends there instead,
/// and no longer than half of either: fingers let go late, no two notes at once.
pub(crate) const LATE: Micros = Micros(100_000);

/// How long before its time a chord of more notes than the bow plays at once begins,
/// with its lower strings; at most half of the time since the note before.
pub(crate) const BREAKS: Micros = Micros(150_000);

/// How far under a note alone each of those is, in dB.
pub(crate) const BROKEN_DB: f64 = 3.0;

/// What sounds from one start of notes to the next.
struct Moment {
    start: Micros,
    end: Micros,
    /// The notes that start, and with those held on all that sound.
    new: Vec<usize>,
    sounding: Vec<usize>,
}

/// The harmony of `notes`, in any order, bowed on `cello`, as [`bowed::bowed`] does a
/// melody. Refused where its hand cannot hold it, or a slur has nothing before it.
pub(crate) fn bowed(
    cello: &Cello,
    notes: &[HarmonyNote],
    leading: &Leading,
    tempo_factor: f64,
    line: &Line,
) -> Result<Vec<Placed>, Error> {
    let mut ends: Vec<Micros> = notes.iter().map(end_of).collect();
    let mut moments = moments(notes, &mut ends, tempo_factor);
    let sounding: Vec<Vec<usize>> = moments.iter().map(|m| m.sounding.clone()).collect();
    let hz: Vec<f64> = notes.iter().map(|note| note.hz).collect();
    let unreachable = |k: usize| {
        let mut keys: Vec<u8> = sounding[k].iter().map(|&n| notes[n].key).collect();
        keys.sort_unstable();
        Error::UnreachableChord {
            keys,
            at: notes[moments[k].new[0]].at,
        }
    };
    // The bow can leave a string only for a chord that starts there.
    let held = |m: &Moment| m.sounding.len() > AT_ONCE && m.new.len() < m.sounding.len();
    let strings = hand::strings(cello, &hz, &sounding);
    let first = strings.as_ref().err().copied();
    let refused = moments.iter().position(held).into_iter().chain(first).min();
    if let Some(k) = refused {
        return Err(unreachable(k));
    }
    let strings = strings.expect("strings for all");
    if !reach_slurs(notes, &mut moments) {
        return Err(Error::Unsupported {
            instrument: InstrumentKind::Cello,
            what: Capability::Slur,
        });
    }
    let together: Vec<bool> = (0..notes.len())
        .map(|n| sounding.iter().any(|s| s.len() > 1 && s.contains(&n)))
        .collect();
    let under = from_db(-UNDER_DB);
    let spread = as_timed(CHORD_SPREAD, tempo_factor);
    let mut events = Vec::with_capacity(moments.len());
    let mut stops: Vec<Vec<Stop>> = Vec::with_capacity(moments.len());
    for moment in &moments {
        let length = Micros(moment.end.0 - moment.start.0);
        let bowed = on_the_bow(notes, &moment.sounding);
        let lead = lead_of(notes, leading, spread, &bowed);
        // Beside the loudest, so that a clip is no louder than notes alone.
        let gains = bowed.iter().map(|&n| notes[n].gain);
        let gain = gains.fold(0.0, f64::max);
        let share = |n: usize| {
            let beside = if gain > 0.0 {
                notes[n].gain / gain
            } else {
                1.0
            };
            if leading.lead && n != lead {
                under * beside
            } else {
                beside
            }
        };
        stops.push(
            (bowed.iter())
                .map(|&n| Stop {
                    hz: notes[n].hz,
                    string: strings[n],
                    open: hand::is_open(cello, notes[n].hz, strings[n], together[n]),
                    // One that ends just before the others ends with them.
                    length: if ends[n].0 >= moment.end.0 - TOUCHING.0 {
                        length
                    } else {
                        Micros(ends[n].0 - moment.start.0)
                    },
                    share: share(n),
                    under: leading.lead && n != lead,
                })
                .collect(),
        );
        let moves = &notes[lead_of(notes, leading, spread, &moment.new)];
        let weights = moment.new.iter().filter_map(|&n| notes[n].loud_as);
        let accent = weights.reduce(f64::max);
        events.push(MelodyEvent {
            start: moment.start,
            length,
            // Without a lead all are as under one.
            gain: if leading.lead || leading.equal {
                gain
            } else {
                under * gain
            },
            accent: accent.map_or(1.0, |w| accent::gain(InstrumentKind::Cello, w)),
            join: join_of(notes, moment),
            ..line_note(moves)
        });
    }
    let mut joins = joins(notes, &ends, &moments, &events);
    // Notes one by one are a melody.
    if sounding.iter().all(|notes| notes.len() == 1) {
        stops.clear();
    }
    if moments.iter().any(|m| m.sounding.len() > AT_ONCE) {
        break_chords(
            cello,
            notes,
            &moments,
            &strings,
            &mut events,
            &mut joins,
            &mut stops,
        );
    }
    Ok(bowed::placed(cello, &events, joins, &stops, line))
}

/// Those of `sounding` that the bow stays on: the highest, as many as it plays at once.
fn on_the_bow(notes: &[HarmonyNote], sounding: &[usize]) -> Vec<usize> {
    let mut rising = sounding.to_vec();
    if rising.len() > AT_ONCE {
        rising.sort_by_key(|&n| notes[n].key);
        rising.drain(..rising.len() - AT_ONCE);
    }
    rising
}

/// Lets the bow play the lower strings of each chord of more than it plays at once
/// before the others, in `events`, the line of `moments`, and what goes with it: from
/// them it goes on to the highest, heard in time.
fn break_chords(
    cello: &Cello,
    notes: &[HarmonyNote],
    moments: &[Moment],
    strings: &[usize],
    events: &mut Vec<MelodyEvent>,
    joins: &mut Vec<Join>,
    stops: &mut Vec<Vec<Stop>>,
) {
    // How the bow goes on does not hang on what a chord takes off the note before.
    for k in 1..events.len() {
        if joins[k] == Join::Auto && events[k - 1].end() == events[k].start {
            joins[k] = if bowed::turns(&events[k - 1], &events[k], Join::Auto) {
                TURNED
            } else {
                Join::Slur
            };
        }
    }
    for k in (0..moments.len()).rev() {
        let moment = &moments[k];
        if moment.sounding.len() <= AT_ONCE {
            continue;
        }
        let start = events[k].start;
        let since = k.checked_sub(1).map(|k| start.0 - events[k].start.0);
        let length = Micros(since.map_or(BREAKS.0, |since| BREAKS.0.min(since / 2)));
        let begins = Micros(start.0 - length.0);
        if length.0 == 0 {
            continue;
        }
        if let Some(before) = k.checked_sub(1) {
            let left = Micros(begins.0 - events[before].start.0);
            events[before].length = events[before].length.min(left);
            for stop in &mut stops[before] {
                stop.length = stop.length.min(left);
            }
        }
        let stays = on_the_bow(notes, &moment.sounding);
        let gain = events[k].gain;
        let lower = moment.sounding.iter().filter(|n| !stays.contains(n));
        let lower = lower.map(|&n| Stop {
            hz: notes[n].hz,
            string: strings[n],
            open: hand::is_open(cello, notes[n].hz, strings[n], true),
            length,
            share: from_db(-BROKEN_DB)
                * if gain > 0.0 {
                    notes[n].gain / gain
                } else {
                    1.0
                },
            under: false,
        });
        stops.insert(k, lower.collect());
        // Phrased and drawn as the note that it leads to.
        let first = MelodyEvent {
            start: begins,
            length,
            ..line_note(&notes[moment.new[0]])
        };
        let first = MelodyEvent {
            hz: events[k].hz,
            written: events[k].written,
            key: events[k].key,
            seed: events[k].seed,
            gain,
            accent: events[k].accent,
            ..first
        };
        events.insert(k, first);
        joins.insert(k + 1, Join::Slur);
    }
}

fn end_of(note: &HarmonyNote) -> Micros {
    Micros(note.start.0.saturating_add(note.length.0))
}

/// `note` as one of a melody.
fn line_note(note: &HarmonyNote) -> MelodyEvent {
    MelodyEvent {
        at: note.at,
        hz: note.hz,
        written: note.written_hz,
        key: note.key,
        start: note.start,
        length: note.length,
        join: note.join,
        phone: None,
        seed: note.seed,
        emphasis: note.emphasis,
        palm: note.palm,
        swell: note.swell,
        goes_on: note.goes_on,
        counts_as: note.counts_as,
        gain: note.gain,
        accent: 1.0,
        weight: note.weight,
    }
}

/// The notes of `notes` that start together, in order, and what sounds with them up
/// to the next; `ends` of notes that end late brought forward.
fn moments(notes: &[HarmonyNote], ends: &mut [Micros], tempo_factor: f64) -> Vec<Moment> {
    let timed = |own: Micros| as_timed(own, tempo_factor).0;
    let (spread, span, late) = (timed(CHORD_SPREAD), timed(CHORD_SPAN), timed(LATE));
    let mut order: Vec<usize> = (0..notes.len())
        .filter(|&n| notes[n].length.0 > 0)
        .collect();
    order.sort_by_key(|&n| notes[n].start);
    let mut groups: Vec<Vec<usize>> = Vec::new();
    for n in order {
        let start = notes[n].start.0;
        let chord = groups.last_mut().filter(|group| {
            let (first, last) = (group[0], group[group.len() - 1]);
            start - notes[last].start.0 <= spread
                && start - notes[first].start.0 <= span
                // One after another they are a line, however quick.
                && group.iter().all(|&of| {
                    let (length, own) = (notes[of].length.0, notes[n].length.0);
                    ends[of].0 - start > late.min(length.min(own) / 2)
                })
        });
        match chord {
            // One pitch sounds once.
            Some(group) => match group.iter().find(|&&of| notes[of].hz == notes[n].hz) {
                Some(&of) => ends[of] = ends[of].max(ends[n]),
                None => group.push(n),
            },
            None => groups.push(vec![n]),
        }
    }
    let highest = |group: &[usize]| {
        let highest = group.iter().copied().max_by_key(|&n| notes[n].key);
        notes[highest.expect("a note")].start
    };
    let starts: Vec<Micros> = groups.iter().map(|group| highest(group)).collect();
    let mut moments: Vec<Moment> = Vec::with_capacity(groups.len());
    for (new, start) in groups.into_iter().zip(starts) {
        let shortest = new.iter().map(|&n| ends[n].0 - start.0).min().unwrap_or(0);
        let mut sounding = Vec::new();
        if let Some(before) = moments.last_mut() {
            for n in on_the_bow(notes, &before.sounding) {
                let over = ends[n].0 - start.0;
                let length = ends[n].0 - notes[n].start.0;
                let again = new.iter().any(|&of| notes[of].hz == notes[n].hz);
                if over > 0 && (again || over <= late.min(length.min(shortest) / 2)) {
                    ends[n] = start;
                } else if over > 0 {
                    sounding.push(n);
                }
            }
            let last = on_the_bow(notes, &before.sounding);
            let last = last.into_iter().map(|n| ends[n]).max();
            before.end = last.unwrap_or(start).min(start);
        }
        sounding.extend(&new);
        let end = on_the_bow(notes, &sounding).into_iter().map(|n| ends[n]);
        let end = end.max().unwrap_or(start);
        moments.push(Moment {
            start,
            end,
            new,
            sounding,
        });
    }
    moments
}

/// The note that leads `of` these: the highest of the given line, else the highest.
fn lead_of(notes: &[HarmonyNote], leading: &Leading, spread: Micros, of: &[usize]) -> usize {
    let sung = |n: usize| {
        let near = |start: Micros| (start.0 - notes[n].start.0).abs() <= spread.0;
        (leading.sung.iter()).any(|&(start, key)| key == notes[n].key && near(start))
    };
    let highest = of.iter().copied().max_by_key(|&n| (sung(n), notes[n].key));
    highest.expect("a note")
}

/// Takes up the gaps before the slurs among `moments`, too short to hear; whether all
/// slurred notes have others before them to be slurred to, none of their pitch but of
/// an ornament.
fn reach_slurs(notes: &[HarmonyNote], moments: &mut [Moment]) -> bool {
    for k in 0..moments.len() {
        if join_of(notes, &moments[k]) != Join::Slur {
            continue;
        }
        let (before, now) = moments.split_at_mut(k);
        let Some(last) = before.last_mut() else {
            return false;
        };
        let again = struck_again(notes, last, &now[0]);
        let other = again.is_none_or(|(b, n)| notes[b].written_hz != notes[n].written_hz);
        if now[0].start.0 - last.end.0 > TOUCHING.0 || !other {
            return false;
        }
        last.end = now[0].start;
    }
    true
}

/// How the notes that start at `moment` are to follow: on the same bow where one is.
fn join_of(notes: &[HarmonyNote], moment: &Moment) -> Join {
    let joins = moment.new.iter().map(|&n| notes[n].join);
    let first = joins.max_by_key(|join| match join {
        Join::Slur => 2,
        Join::Onset(_) => 1,
        Join::Auto => 0,
    });
    first.unwrap_or(Join::Auto)
}

/// A note of `last` and one of its pitch that starts at `now`.
fn struck_again(notes: &[HarmonyNote], last: &Moment, now: &Moment) -> Option<(usize, usize)> {
    now.new.iter().find_map(|&n| {
        let same = |&b: &usize| notes[b].hz == notes[n].hz;
        let before = last.sounding.iter().copied().find(same);
        before.map(|b| (b, n))
    })
}

/// How the bow goes on to each of `line`, the notes of `moments`: as in a melody, but
/// that it turns for a pitch struck again on either string, and stays for a note held
/// over others where that started on it and is no longer than a bow.
fn joins(
    notes: &[HarmonyNote],
    ends: &[Micros],
    moments: &[Moment],
    line: &[MelodyEvent],
) -> Vec<Join> {
    let mut joins = bowed::joins(line);
    // Where the bow started.
    let mut bow = 0;
    for k in 1..moments.len() {
        let (last, now) = (&moments[k - 1], &moments[k]);
        let begun = moments[bow].start;
        let held = now.sounding.iter().any(|&n| {
            let since =
                last.sounding.contains(&n) && moments[bow..k].iter().any(|m| m.new.contains(&n));
            since && ends[n].0 - begun.0 <= LONGEST_BOW.0
        });
        if last.end != now.start {
            bow = k;
        } else if struck_again(notes, last, now).is_some() {
            if !matches!(joins[k], Join::Onset(_)) {
                joins[k] = TURNED;
            }
            bow = k;
        } else if held && line[k].join == Join::Auto {
            joins[k] = Join::Slur;
        } else if bowed::turns(&line[k - 1], &line[k], joins[k]) {
            bow = k;
        }
    }
    joins
}
