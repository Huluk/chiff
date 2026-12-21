//! The note-ons of a standard MIDI file, for checking a choir's notes
//! against its score; ported from Tontreffer's `csd_midi_lib.rb`.

use chiff_tune::{Error, Result};

/// The note-ons (velocity above 0) of all tracks of the MIDI file
/// `data`: each its time in seconds (by the file's tempo changes) and key,
/// in order of time. Refuses SMPTE timing and data cut short.
pub fn note_ons(data: &[u8]) -> Result<Vec<(f64, u8)>> {
    let mut file = Reader { data, at: 0 };
    if file.take(4)? != b"MThd" {
        return Err(Error::new("not a MIDI file"));
    }
    let header = file.u32()? as usize;
    let fields = file.take(header)?;
    let division = match fields {
        [_, _, _, _, high, low, ..] if high & 0x80 == 0 => u16::from_be_bytes([*high, *low]),
        _ => return Err(Error::new("MIDI timing in SMPTE frames or no division")),
    };
    if division == 0 {
        return Err(Error::new("MIDI division 0"));
    }
    let mut events = Vec::new();
    while file.at < data.len() {
        let id = file.take(4)?;
        let len = file.u32()? as usize;
        let chunk = file.take(len)?;
        if id == b"MTrk" {
            track(chunk, &mut events)?;
        }
    }
    events.sort_by_key(|e| e.0);
    let (mut tempo, mut last, mut seconds) = (500_000.0, 0, 0.0);
    let mut ons = Vec::new();
    for (tick, event) in events {
        seconds += (tick - last) as f64 * tempo / 1e6 / f64::from(division);
        last = tick;
        match event {
            Event::Tempo(t) => tempo = f64::from(t),
            Event::On(key) => ons.push((seconds, key)),
        }
    }
    Ok(ons)
}

enum Event {
    Tempo(u32),
    On(u8),
}

fn track(data: &[u8], events: &mut Vec<(u64, Event)>) -> Result<()> {
    let mut r = Reader { data, at: 0 };
    let (mut tick, mut status) = (0u64, 0u8);
    while r.at < data.len() {
        tick += r.varlen()?;
        if r.peek()? >= 0x80 {
            status = r.byte()?;
        }
        match status {
            0xff => {
                let kind = r.byte()?;
                let len = r.varlen()? as usize;
                let body = r.take(len)?;
                if let (0x51, [a, b, c, ..]) = (kind, body) {
                    events.push((tick, Event::Tempo(u32::from_be_bytes([0, *a, *b, *c]))));
                }
            }
            0xf0 | 0xf7 => {
                let len = r.varlen()? as usize;
                r.take(len)?;
            }
            0x80..=0xef => {
                let kind = status & 0xf0;
                let key = r.byte()?;
                if kind != 0xc0 && kind != 0xd0 {
                    let velocity = r.byte()?;
                    if kind == 0x90 && velocity > 0 {
                        events.push((tick, Event::On(key)));
                    }
                }
            }
            _ => return Err(Error::new(format!("MIDI status {status:#x} not read"))),
        }
    }
    Ok(())
}

struct Reader<'a> {
    data: &'a [u8],
    at: usize,
}

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8]> {
        let end = self.at.checked_add(n).filter(|&e| e <= self.data.len());
        let Some(end) = end else {
            return Err(Error::new("MIDI data cut short"));
        };
        let bytes = &self.data[self.at..end];
        self.at = end;
        Ok(bytes)
    }

    fn peek(&self) -> Result<u8> {
        self.data
            .get(self.at)
            .copied()
            .ok_or_else(|| Error::new("MIDI data cut short"))
    }

    fn byte(&mut self) -> Result<u8> {
        Ok(self.take(1)?[0])
    }

    fn u32(&mut self) -> Result<u32> {
        let b = self.take(4)?;
        Ok(u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
    }

    fn varlen(&mut self) -> Result<u64> {
        let mut value = 0u64;
        for _ in 0..4 {
            let b = self.byte()?;
            value = (value << 7) | u64::from(b & 0x7f);
            if b < 0x80 {
                return Ok(value);
            }
        }
        Err(Error::new("MIDI number longer than 4 bytes"))
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A MIDI file of one track at `division` ticks a beat with `events`
    /// (delta ticks, then the event's bytes).
    pub(crate) fn midi(division: u16, events: &[(u8, &[u8])]) -> Vec<u8> {
        let mut track = Vec::new();
        for (delta, bytes) in events {
            track.push(*delta);
            track.extend_from_slice(bytes);
        }
        let mut data = b"MThd\0\0\0\x06\0\0\0\x01".to_vec();
        data.extend_from_slice(&division.to_be_bytes());
        data.extend_from_slice(b"MTrk");
        data.extend_from_slice(&(track.len() as u32).to_be_bytes());
        data.extend_from_slice(&track);
        data
    }

    #[test]
    fn note_ons_in_seconds_by_the_tempo() {
        let data = midi(
            100,
            &[
                (0, &[0x90, 60, 64]),
                (100, &[62, 64]),
                (0, &[0xff, 0x51, 3, 0x0f, 0x42, 0x40]),
                (0, &[0x80, 60, 0]),
                (50, &[0x90, 64, 0]),
                (50, &[0xc0, 5]),
                (0, &[0x90, 67, 1]),
                (0, &[0xff, 0x2f, 0]),
            ],
        );
        assert_eq!(note_ons(&data).unwrap(), [(0.0, 60), (0.5, 62), (1.5, 67)]);
        assert!(note_ons(&data[..data.len() - 2]).is_err());
        let mut smpte = data.clone();
        smpte[12] = 0xe7;
        assert!(note_ons(&smpte).is_err());
        assert!(note_ons(b"RIFF").is_err());
    }
}
