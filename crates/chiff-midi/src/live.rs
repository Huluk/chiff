//! The bytes a keyboard sends while it is played.

use chiff::{Instrument, InstrumentKind, LiveEvent, LiveNote, PianoPedal};

use crate::part::{Touch, level_db};

/// Reads the messages of a MIDI keyboard, as they come, into what a
/// [`chiff::LivePlayer`] plays.
///
/// ```
/// use chiff::{Instrument, LiveEvent, Piano};
/// use chiff_midi::LiveInput;
///
/// let mut input = LiveInput::new(&Instrument::Piano(Piano::default()));
/// // C4 struck and let go, as it comes from the keyboard.
/// let mut events = Vec::new();
/// input.read(&[0x90, 60, 80, 0x80, 60, 0], |event| events.push(event));
/// assert!(matches!(events[0], LiveEvent::On(note) if note.key == 60));
/// assert_eq!(events[1], LiveEvent::Off(60));
/// ```
///
/// Read are keys struck and let go, the sustaining pedal, volume and
/// expression, the messages that let all notes go or silence them, and the modes
/// for one note at a time, which slurs the flute and the clarinet, and for several.
/// On a guitar the sustaining pedal or the legato one, held down, slurs the keys
/// ([`LiveEvent::Slurs`]).
/// Velocity, volume and expression are as loud as in a file
/// ([`crate::MidiPart::track`]). All else is left out: the pitch wheel,
/// pressure, a change of the program, the clock, a maker's own messages.
///
/// It neither allocates nor fails, so it may be used in an audio callback.
#[derive(Debug, Clone, PartialEq)]
pub struct LiveInput {
    touch: Touch,
    guitar: bool,
    /// Whether the sustaining pedal and the legato one are down, on a guitar.
    slurs: [bool; 2],
    channel: Option<u8>,
    gain_db: f64,
    volume: u8,
    expression: u8,
    /// The message being read, 0 for none: data without one are left out.
    status: u8,
    /// Its first data byte, if there.
    first: Option<u8>,
}

impl LiveInput {
    /// For the keys of `instrument`, which says what a velocity does, on all
    /// channels.
    pub fn new(instrument: &Instrument) -> LiveInput {
        LiveInput {
            touch: Touch::of(instrument),
            guitar: instrument.kind() == InstrumentKind::Guitar,
            slurs: [false; 2],
            channel: None,
            gain_db: 0.0,
            volume: 100,
            expression: 127,
            status: 0,
            first: None,
        }
    }

    /// Of `channel` alone, from 0 to 15.
    pub fn channel(self, channel: u8) -> LiveInput {
        LiveInput {
            channel: Some(channel),
            ..self
        }
    }

    /// Every note at `gain_db` on top of its velocity's. Each is at note loudness
    /// by itself: −9 dB leaves room for eight at once under the peak limit.
    pub fn gain_db(self, gain_db: f64) -> LiveInput {
        LiveInput { gain_db, ..self }
    }

    /// Reads the next `bytes` and hands each event to `play`, in order. A message may
    /// be cut anywhere between two calls, leave out a status that stays the same,
    /// and have the clock's bytes in its midst.
    pub fn read(&mut self, bytes: &[u8], mut play: impl FnMut(LiveEvent)) {
        for &byte in bytes {
            match byte {
                // The clock and its like, anywhere.
                0xf8.. => {}
                0x80.. => {
                    // A maker's own message and the other ones of the system
                    // run up to the next status: their data are of none of ours.
                    self.status = if byte < 0xf0 { byte } else { 0 };
                    self.first = None;
                }
                data => self.data(data, &mut play),
            }
        }
    }

    fn data(&mut self, data: u8, play: &mut impl FnMut(LiveEvent)) {
        let kind = self.status & 0xf0;
        // None at all, a program, and pressure on the channel.
        if matches!(kind, 0 | 0xc0 | 0xd0) {
            return;
        }
        let Some(first) = self.first.take() else {
            self.first = Some(data);
            return;
        };
        let channel = self.status & 0x0f;
        if self.channel.is_some_and(|own| own != channel) {
            return;
        }
        match kind {
            0x90 if data > 0 => {
                let (gain_db, emphasis) = self.touch.play(data);
                let note = LiveNote::new(first)
                    .gain_db(gain_db + self.gain_db)
                    .emphasis(emphasis);
                play(LiveEvent::On(note));
            }
            0x80 | 0x90 => play(LiveEvent::Off(first)),
            0xb0 => self.control(first, data, play),
            _ => {}
        }
    }

    fn control(&mut self, number: u8, value: u8, play: &mut impl FnMut(LiveEvent)) {
        match number {
            7 => {
                self.volume = value;
                play(self.gain());
            }
            11 => {
                self.expression = value;
                play(self.gain());
            }
            64 | 68 if self.guitar => {
                self.slurs[usize::from(number == 68)] = value >= 64;
                play(self.slurs());
            }
            64 => play(LiveEvent::Pedal(if value >= 64 {
                PianoPedal::DOWN
            } else {
                PianoPedal::UP
            })),
            120 => play(LiveEvent::Silence),
            // Controllers as at first, but for the volume, by the standard.
            121 => {
                self.expression = 127;
                play(self.gain());
                if self.guitar {
                    self.slurs = [false; 2];
                    play(self.slurs());
                } else {
                    play(LiveEvent::Pedal(PianoPedal::UP));
                }
            }
            // All notes off, and the modes that imply it, the last two of them
            // for one note at a time and for several.
            123..=125 => play(LiveEvent::AllOff),
            126.. => {
                play(LiveEvent::AllOff);
                // A guitar's slurs are for its pedals.
                if !self.guitar {
                    play(LiveEvent::Slurs(number == 126));
                }
            }
            _ => {}
        }
    }

    fn slurs(&self) -> LiveEvent {
        LiveEvent::Slurs(self.slurs != [false; 2])
    }

    fn gain(&self) -> LiveEvent {
        LiveEvent::Gain(level_db(self.volume, 100) + level_db(self.expression, 127))
    }
}
