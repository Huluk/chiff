# The room of a timeline

How `Timeline::room` is made and mixed (`crates/chiff/src/timeline/room/`). What it is fitted
to and how close it comes: [its recipe](../../tuning/rooms/README.md). How to use it:
[the timeline](../timeline.md#a-room).

## What comes back

A room is fourteen numbers: in seven octaves from 125 Hz to 8 kHz how long it takes to fall
by 60 dB, and how much energy comes back against the sound itself. No recording is part of
chiff.

`tail.rs` makes of them what comes back of a click, once for a timeline's rate:

- noise, seeded, another on the left than on the right, so that a room is wide in stereo;
- its spectrum formed in windows twice as long as a block, overlapping by half, each as the
  room sounds at its middle; between the octaves in a line, constant below 125 Hz down to
  65 Hz, nothing below 25 Hz, falling by 12 dB per octave above 8 kHz;
- it starts 4 ms after the sound and swells in over 30 ms: until then a real room gives back
  single echoes, which are left out;
- it is 1.2 times as long as its longest octave takes to fall by 60 dB, faded out over the
  last tenth. Each frequency is dropped by the same rule, some 72 dB down, which saves much
  of the work.

## How loud

`amount` multiplies what comes back, so that 0.5 is 6 dB less. 1 is the level the owner chose
by ear; more is not offered.

The parts are turned down as the room comes up, by the energy that comes back in the octaves
from 250 Hz to 2 kHz, so that a held note stays as loud. On three pieces (organ, cello,
piano) the loudest 400 ms moved by −0.9 to +0.2 dB in the three rooms. A click loses all that
the room takes, up to 8 dB in the church. Adding the room without turning the parts down
would have pushed pieces into the peak limit.

In stereo the room takes up the parts as mixed to mono, whatever their pan, and gives each
side 3 dB less than in mono, as a part in the middle has. The room comes before the peak
limit.

## Mixed the same from any start

A mixer gives the same samples from any start and in any block size, so the room cannot feed
back: a sample must hang on a bounded stretch before it. `reverb.rs` convolves the sum with
the tail in blocks (uniformly partitioned, overlap-save; `fft.rs`):

- blocks of a power of two of samples, 16 to 32 ms, start at multiples of their length,
  whatever is asked for;
- a block takes the spectra of the sum over the tail's length before it, kept in a ring;
- after a seek all of these are worked out again, from the sum alone.

So a mixer looks up to one block ahead, and a sound not rendered yet stops it at the start of
its block; and `render_next(from)` counts what sounded up to the tail's length before `from`
(`Depth` in `progress.rs`).

Spectra are kept and multiplied in f32, to go through less memory; the transforms are in
f64. Against the plain convolution a sample is off by less than 10^-5, most of it what is
dropped at the end of the tail.

Times on one core of the cloud machine this was written on, church, stereo, 48 kHz
(`cargo test -p chiff --release takes_how_long -- --ignored --nocapture`, 2026-12-29):

| What | Takes |
|---|---|
| `Timeline::room` | 11 ms |
| a block of 1024 samples (21 ms of sound) | 0.11 ms |
| the first `fill` after a `seek` | 2 ms |

## Not taken

- **The recordings themselves** as the tail: larger, tied to one seat, a balloon's own sound
  in them, and one more licence to carry in the crate.
- **A network of delays that feeds back** (Schroeder, Jot): cheaper still, but every sample
  hangs on all before it.
- **A place outdoors**: hardly differs from dry.
- **Rendering the room ahead** on the threads of `render_next`: the audio thread would have
  less to do, but at 0.5 % of a core that is not needed.

## Still open

- Single early echoes, which tell how large a room is and how near its walls are. The
  recordings here do not say how loud they are against the sound itself.
- `Live` has no room yet.
