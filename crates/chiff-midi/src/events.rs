//! The bytes of a file: its header and, track by track, its notes and what
//! else is heard, at their ticks.

use std::collections::{HashMap, VecDeque};

use crate::Error;

/// What a file's ticks are.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Division {
    /// So many to a quarter note, whose length the tempo gives.
    Quarter(u16),
    /// Each `micros / per` µs, whatever the tempo.
    Fixed { micros: u32, per: u32 },
}

/// A note as written: from tick `on` to tick `off`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Written {
    pub(crate) track: usize,
    pub(crate) channel: u8,
    pub(crate) key: u8,
    pub(crate) velocity: u8,
    pub(crate) on: u64,
    pub(crate) off: u64,
}

/// What is no note.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Change {
    /// µs to a quarter note.
    Tempo(u32),
    /// Beats to a bar and their unit.
    Metre(u8, u8),
    Controller {
        channel: u8,
        number: u8,
        value: u8,
    },
    Program {
        channel: u8,
        program: u8,
    },
    /// From 0 to 16383, 8192 for none.
    Bend {
        channel: u8,
        value: u16,
    },
}

/// A file read, not yet put together.
#[derive(Debug, PartialEq)]
pub(crate) struct Events {
    pub(crate) division: Division,
    /// By track, then by where they start.
    pub(crate) notes: Vec<Written>,
    /// By tick, those of one tick by track and place in it.
    pub(crate) changes: Vec<(u64, Change)>,
    /// The name of each track, if it has one.
    pub(crate) names: Vec<Option<String>>,
}

pub(crate) fn read(data: &[u8]) -> Result<Events, Error> {
    let mut file = Reader { data, at: 0 };
    if data.get(..4) != Some(b"MThd") {
        return Err(Error::NotMidi);
    }
    file.at = 4;
    let length = file.u32()? as usize;
    let end = file.end_of(length)?;
    let format = file.u16()?;
    let _tracks = file.u16()?;
    let at = file.at;
    let division = file.u16()?;
    if format > 1 {
        return Err(Error::Format(format));
    }
    let mut events = Events {
        division: division_of(division).ok_or(Error::Malformed {
            what: "no length of a tick",
            at,
        })?,
        notes: Vec::new(),
        changes: Vec::new(),
        names: Vec::new(),
    };
    file.at = end.max(file.at);
    // Fewer bytes than a chunk's head are padding.
    while data.len() - file.at >= 8 {
        let kind = file.take(4)?;
        let length = file.u32()? as usize;
        let end = file.end_of(length)?;
        if kind == b"MTrk" {
            let track = Reader {
                data: &data[..end],
                at: file.at,
            };
            read_track(track, &mut events)?;
        }
        file.at = end;
    }
    events.changes.sort_by_key(|&(tick, _)| tick);
    Ok(events)
}

fn division_of(field: u16) -> Option<Division> {
    let [high, low] = field.to_be_bytes();
    if high & 0x80 == 0 {
        return (field > 0).then_some(Division::Quarter(field));
    }
    let frames = high.wrapping_neg();
    // 29 stands for 30 frames in 1.001 s.
    let (frames, micros) = match frames {
        24 | 25 | 30 => (frames, 1_000_000),
        29 => (30, 1_001_000),
        _ => return None,
    };
    let per = u32::from(frames) * u32::from(low);
    (per > 0).then_some(Division::Fixed { micros, per })
}

/// Reads the events of the track `r` holds up to its end.
fn read_track(mut r: Reader, events: &mut Events) -> Result<(), Error> {
    let track = events.names.len();
    let mut name = None;
    let mut tick = 0u64;
    let mut status = None;
    // The notes that sound, by channel and key, those struck first first.
    let mut open: HashMap<(u8, u8), VecDeque<usize>> = HashMap::new();
    while r.at < r.data.len() {
        tick += u64::from(r.varlen()?);
        let at = r.at;
        if r.peek()? >= 0x80 {
            let byte = r.byte()?;
            match byte {
                0xff => {
                    let kind = r.byte()?;
                    let length = r.varlen()? as usize;
                    let body = r.take(length)?;
                    match (kind, body) {
                        (0x2f, _) => break,
                        (0x03, text) if name.is_none() && !text.is_empty() => {
                            name = Some(text_of(text));
                        }
                        (0x51, &[a, b, c, ..]) => {
                            let tempo = u32::from_be_bytes([0, a, b, c]);
                            events.changes.push((tick, Change::Tempo(tempo)));
                        }
                        (0x58, &[beats, power, ..]) if beats > 0 && power <= 6 => {
                            let metre = Change::Metre(beats, 1 << power);
                            events.changes.push((tick, metre));
                        }
                        _ => {}
                    }
                    continue;
                }
                0xf0 | 0xf7 => {
                    let length = r.varlen()? as usize;
                    r.take(length)?;
                    continue;
                }
                0xf1.. => {
                    return Err(Error::Malformed {
                        what: "a message only sent live",
                        at,
                    });
                }
                _ => status = Some(byte),
            }
        }
        let Some(status) = status else {
            return Err(Error::Malformed {
                what: "data of no message",
                at,
            });
        };
        let channel = status & 0x0f;
        let first = r.data_byte()?;
        let second = match status & 0xf0 {
            0xc0 | 0xd0 => 0,
            _ => r.data_byte()?,
        };
        match status & 0xf0 {
            0x90 if second > 0 => {
                open.entry((channel, first))
                    .or_default()
                    .push_back(events.notes.len());
                events.notes.push(Written {
                    track,
                    channel,
                    key: first,
                    velocity: second,
                    on: tick,
                    off: tick,
                });
            }
            0x80 | 0x90 => {
                if let Some(note) = open
                    .get_mut(&(channel, first))
                    .and_then(VecDeque::pop_front)
                {
                    events.notes[note].off = tick;
                }
            }
            0xb0 => {
                // All sound off, all notes off and the modes that imply it.
                if first == 120 || first >= 123 {
                    for (_, notes) in open.iter_mut().filter(|((c, _), _)| *c == channel) {
                        for note in notes.drain(..) {
                            events.notes[note].off = tick;
                        }
                    }
                }
                events.changes.push((
                    tick,
                    Change::Controller {
                        channel,
                        number: first,
                        value: second,
                    },
                ));
            }
            0xc0 => events.changes.push((
                tick,
                Change::Program {
                    channel,
                    program: first,
                },
            )),
            0xe0 => events.changes.push((
                tick,
                Change::Bend {
                    channel,
                    value: u16::from(second) << 7 | u16::from(first),
                },
            )),
            // Pressure on a key or a channel.
            _ => {}
        }
    }
    // Never let go: they sound to the track's end.
    for note in open.into_values().flatten() {
        events.notes[note].off = tick;
    }
    events.names.push(name);
    Ok(())
}

/// As UTF-8, or else as Latin-1, which old files are in.
fn text_of(bytes: &[u8]) -> String {
    match std::str::from_utf8(bytes) {
        Ok(text) => text.to_owned(),
        Err(_) => bytes.iter().map(|&byte| char::from(byte)).collect(),
    }
}

struct Reader<'a> {
    data: &'a [u8],
    at: usize,
}

impl<'a> Reader<'a> {
    /// The place `length` bytes on, if they are there.
    fn end_of(&self, length: usize) -> Result<usize, Error> {
        self.at
            .checked_add(length)
            .filter(|&end| end <= self.data.len())
            .ok_or(Error::CutShort)
    }

    fn take(&mut self, length: usize) -> Result<&'a [u8], Error> {
        let end = self.end_of(length)?;
        let bytes = &self.data[self.at..end];
        self.at = end;
        Ok(bytes)
    }

    fn peek(&self) -> Result<u8, Error> {
        self.data.get(self.at).copied().ok_or(Error::CutShort)
    }

    fn byte(&mut self) -> Result<u8, Error> {
        let byte = self.peek()?;
        self.at += 1;
        Ok(byte)
    }

    fn data_byte(&mut self) -> Result<u8, Error> {
        match self.byte()? {
            byte @ ..0x80 => Ok(byte),
            _ => Err(Error::Malformed {
                what: "a message cut off by the next",
                at: self.at - 1,
            }),
        }
    }

    fn u16(&mut self) -> Result<u16, Error> {
        Ok(u16::from_be_bytes([self.byte()?, self.byte()?]))
    }

    fn u32(&mut self) -> Result<u32, Error> {
        Ok(u32::from(self.u16()?) << 16 | u32::from(self.u16()?))
    }

    /// A number of 7 bits a byte, at most 4 bytes.
    fn varlen(&mut self) -> Result<u32, Error> {
        let at = self.at;
        let mut value = 0;
        for _ in 0..4 {
            let byte = self.byte()?;
            value = value << 7 | u32::from(byte & 0x7f);
            if byte < 0x80 {
                return Ok(value);
            }
        }
        Err(Error::Malformed {
            what: "a number of more than 4 bytes",
            at,
        })
    }
}
