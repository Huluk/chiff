//! A file put together: ticks as times, and each note with what its channel
//! is set to where it starts.

use chiff::{Micros, PianoPedal};

use crate::Error;
use crate::events::{self, Change, Division, Events};
use crate::part::{MidiNote, MidiPart, pedal_of};

/// General MIDI's channel for percussion, counted from 0.
const PERCUSSION: u8 = 9;

/// The longest file read: a day.
const LONGEST: u128 = 24 * 3600 * 1_000_000;

/// The most bars counted, so that a small broken file cannot ask for more
/// memory than there is.
const MOST_BARS: usize = 1 << 16;

/// A MIDI file read by [`read`].
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq)]
pub struct MidiFile {
    /// One for each instrument of each of its tracks, in the order of its
    /// tracks, then of their first notes; none without a note.
    pub parts: Vec<MidiPart>,
    /// Where each bar starts, and at last where the last one ends, by the
    /// file's metre, 4/4 where it gives none. Empty for a file timed in
    /// frames of a film, one without notes, and one of more than 65 535 bars.
    /// A file that was played freely has a metre too, often one that means
    /// nothing.
    pub bars: Vec<Micros>,
    /// The metre from each time on; at least that at 0.
    pub metres: Vec<(Micros, Metre)>,
}

/// So many beats of a unit to a bar: 6 of 8 for 6/8.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Metre {
    pub beats: u8,
    pub unit: u8,
}

/// Reads a standard MIDI file, of format 0 or 1, from its bytes.
///
/// A file that breaks the format is refused as a whole. What chiff does not
/// play in a sound one, such as pressure on a key, is left out in silence.
pub fn read(bytes: &[u8]) -> Result<MidiFile, Error> {
    let Events {
        division,
        notes,
        changes,
        names,
    } = events::read(bytes)?;
    let clock = Clock::new(division, &changes);
    let last_note = notes.iter().map(|note| note.off).max();
    let end = last_note.unwrap_or(0);
    let last_change = changes.last().map_or(0, |&(tick, _)| tick);
    if clock.exact(end.max(last_change)) > LONGEST {
        return Err(Error::TooLong);
    }

    // In time, to follow the channels; those of one tick as in the file.
    let mut order: Vec<usize> = (0..notes.len()).collect();
    order.sort_by_key(|&i| notes[i].on);
    let mut channels = [const { Channel::NEW }; 16];
    let mut following = changes.iter().peekable();
    let mut parts: Vec<MidiPart> = Vec::new();
    for i in order {
        let note = notes[i];
        while let Some((tick, change)) = following.next_if(|(tick, _)| *tick <= note.on) {
            follow(&mut channels, clock.at(*tick), change);
        }
        let channel = &channels[usize::from(note.channel)];
        let percussion = (note.channel == PERCUSSION).then_some(note.key);
        let program = channel.program;
        let start = clock.at(note.on);
        let played = MidiNote {
            key: note.key,
            start,
            length: Micros(clock.at(note.off).0 - start.0),
            velocity: note.velocity,
            cents: channel.cents(),
            level_db: channel.level_db(),
        };
        let of_it = |part: &&mut MidiPart| {
            (part.track, part.channel, part.program, part.percussion)
                == (note.track, note.channel, program, percussion)
        };
        match parts.iter_mut().find(of_it) {
            Some(part) => part.notes.push(played),
            None => parts.push(MidiPart {
                name: names[note.track].clone(),
                track: note.track,
                channel: note.channel,
                program,
                percussion,
                notes: vec![played],
                pedal: Vec::new(),
            }),
        }
    }
    for (tick, change) in following {
        follow(&mut channels, clock.at(*tick), change);
    }
    let end = clock.at(end);
    for part in &mut parts {
        let channel = &channels[usize::from(part.channel)];
        part.pedal.clone_from(&channel.pedal);
        // Left down, it stays so to the end.
        if channel.depth() != PianoPedal::UP {
            part.pedal.push((end, PianoPedal::UP));
        }
    }
    parts.sort_by_key(|part| part.track);
    let (bars, metres) = measure(&clock, &changes, last_note);
    Ok(MidiFile {
        parts,
        bars,
        metres,
    })
}

fn follow(channels: &mut [Channel; 16], time: Micros, change: &Change) {
    match *change {
        Change::Program { channel, program } => channels[usize::from(channel)].program = program,
        Change::Bend { channel, value } => channels[usize::from(channel)].bend = value,
        Change::Controller {
            channel,
            number,
            value,
        } => channels[usize::from(channel)].control(time, number, value),
        Change::Tempo(_) | Change::Metre(..) => {}
    }
}

/// What a channel is set to.
struct Channel {
    program: u8,
    bend: u16,
    /// How far the pitch wheel bends, in semitones and cents.
    range: (u8, u8),
    /// The registered parameter that data entry sets, high and low.
    parameter: (u8, u8),
    volume: u8,
    expression: u8,
    /// How far down the pedal is from each time on, each unlike the one before.
    pedal: Vec<(Micros, PianoPedal)>,
}

impl Channel {
    /// As General MIDI has it before anything is set.
    const NEW: Channel = Channel {
        program: 0,
        bend: 8192,
        range: (2, 0),
        parameter: (127, 127),
        volume: 100,
        expression: 127,
        pedal: Vec::new(),
    };

    fn control(&mut self, time: Micros, number: u8, value: u8) {
        match number {
            6 if self.parameter == (0, 0) => self.range.0 = value,
            38 if self.parameter == (0, 0) => self.range.1 = value,
            7 => self.volume = value,
            11 => self.expression = value,
            64 => self.pedal(time, pedal_of(value)),
            // Parameters not registered are none of ours.
            98 | 99 => self.parameter = (127, 127),
            100 => self.parameter.1 = value,
            101 => self.parameter.0 = value,
            121 => {
                self.expression = 127;
                self.bend = 8192;
                self.parameter = (127, 127);
                self.pedal(time, PianoPedal::UP);
            }
            _ => {}
        }
    }

    /// How far down the pedal is now.
    fn depth(&self) -> PianoPedal {
        self.pedal.last().map_or(PianoPedal::UP, |mark| mark.1)
    }

    fn pedal(&mut self, time: Micros, pedal: PianoPedal) {
        if pedal == self.depth() {
            return;
        }
        // Up as soon as down, it was not pressed.
        let pressed = self.pedal.last().is_some_and(|mark| mark.0 == time);
        if pressed && pedal == PianoPedal::UP {
            self.pedal.pop();
        }
        if pedal != self.depth() {
            self.pedal.push((time, pedal));
        }
    }

    fn cents(&self) -> f64 {
        let range = f64::from(self.range.0) * 100.0 + f64::from(self.range.1);
        // Not -0.
        (f64::from(self.bend) - 8192.0) / 8192.0 * range + 0.0
    }

    fn level_db(&self) -> f64 {
        crate::part::level_db(self.volume, 100) + crate::part::level_db(self.expression, 127)
    }
}

/// The time of each tick.
struct Clock {
    /// From each tick on, by the time there: what it is in `1 / per` µs, and
    /// how long each tick is in the same.
    tempos: Vec<(u64, u128, u32)>,
    per: u32,
    /// Whether the ticks are frames', not quarters'.
    fixed: bool,
}

impl Clock {
    fn new(division: Division, changes: &[(u64, Change)]) -> Clock {
        let per = match division {
            Division::Fixed { micros, per } => {
                return Clock {
                    tempos: vec![(0, 0, micros)],
                    per,
                    fixed: true,
                };
            }
            Division::Quarter(ticks) => u32::from(ticks),
        };
        // 120 quarters a minute where the file says nothing.
        let mut clock = Clock {
            tempos: vec![(0, 0, 500_000)],
            per,
            fixed: false,
        };
        for &(tick, change) in changes {
            if let Change::Tempo(tempo) = change {
                let there = clock.scaled(tick);
                clock.tempos.push((tick, there, tempo));
            }
        }
        clock
    }

    /// The time of `tick` in `1 / per` µs, exact.
    fn scaled(&self, tick: u64) -> u128 {
        let after = self.tempos.partition_point(|&(from, ..)| from <= tick);
        let (from, there, each) = self.tempos[after.max(1) - 1];
        there + u128::from(tick - from) * u128::from(each)
    }

    fn exact(&self, tick: u64) -> u128 {
        self.scaled(tick) / u128::from(self.per)
    }

    /// The time of a tick no later than the file's end, to the nearest µs.
    fn at(&self, tick: u64) -> Micros {
        let per = u128::from(self.per);
        Micros(((self.scaled(tick) + per / 2) / per) as i64)
    }
}

/// Where the bars start and the metres, up to the first bar line from `end`,
/// the tick where the last note ends, on.
fn measure(
    clock: &Clock,
    changes: &[(u64, Change)],
    end: Option<u64>,
) -> (Vec<Micros>, Vec<(Micros, Metre)>) {
    let mut metres = vec![(0, Metre { beats: 4, unit: 4 })];
    for &(tick, change) in changes {
        if let Change::Metre(beats, unit) = change {
            let metre = Metre { beats, unit };
            match metres.last_mut() {
                Some(last) if last.0 == tick => last.1 = metre,
                Some(last) if last.1 == metre => {}
                _ => metres.push((tick, metre)),
            }
        }
    }
    let times = metres
        .iter()
        .map(|&(tick, m)| (clock.at(tick), m))
        .collect();
    let Some(end) = end.filter(|_| !clock.fixed) else {
        return (Vec::new(), times);
    };
    let mut bars = Vec::new();
    for (i, &(from, metre)) in metres.iter().enumerate() {
        let next = metres.get(i + 1).map(|&(tick, _)| tick);
        // A bar's length in ticks, over `unit`.
        let (bar, unit) = (
            u64::from(clock.per) * 4 * u64::from(metre.beats),
            u64::from(metre.unit),
        );
        for count in 0.. {
            let tick = from + count * bar / unit;
            if next.is_some_and(|next| tick >= next) {
                break;
            }
            if bars.len() == MOST_BARS {
                return (Vec::new(), times);
            }
            bars.push(clock.at(tick));
            if tick >= end {
                return (bars, times);
            }
        }
    }
    (bars, times)
}
