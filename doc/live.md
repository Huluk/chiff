# Playing live

Strike a key and hear it at once; let it go when you like. Use this for a keyboard, an
instrument on a screen or a game, where nobody knows yet how long a note will be.

```rust
use chiff::{Instrument, Live, LiveEvent, LiveNote, Piano, Session};

let session = Session::new(48_000)?;
let piano = Instrument::Piano(Piano::default());
let (live, mut player) = Live::new(&session, &piano)?;

// On a thread of yours, as long as you play:
while playing() {
    if !live.render_next()? {
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
}

// In the audio callback:
for event in struck_since_the_last_block() {
    player.play(event); // LiveEvent::On(LiveNote::new(60)), LiveEvent::Off(60)
}
player.fill(&mut block); // mono f32
```

To play from a MIDI keyboard now, run [chiff-play](../crates/chiff-play/README.md). It is
also a whole example, with the audio device and the threads.

Live playing is in Rust for now, not yet in C, Dart and JavaScript.

## Which instruments

The piano, the harp, the harpsichord, the guitar, the flute, the clarinet, the organ, the
plain tone and the plucked cello. `Instrument::supports(Capability::Live)` tells. The bowed cello and the voice start a
note otherwise when it is held longer, and the claves and the metronome hold none:
`Live::new` refuses them as [`Unsupported`](errors.md#unsupported).

## The two halves

| | Where | Does |
|---|---|---|
| `Live` | on a thread of yours, or several | `render_next` renders what is needed next |
| `LivePlayer` | in the audio callback | `play` takes the keys, `fill` gives the samples |

- `render_next` gives false when there is nothing to do just now. Wait a millisecond and
  ask again: a note may be struck any time.
- `play` and `fill` never allocate, lock, wait or fail.
- Keys that come in on another thread go to the callback through a queue of yours, such as
  `std::sync::mpsc::sync_channel`. A `LiveEvent` is small and `Copy`.
- Fill whole blocks where you can. The player learns from them how far ahead it has to ask.

## How soon it sounds

- The start of every key is rendered ahead. `Live::ready` tells when all 88 are there, after a
  fraction of a second. A key struck sooner sounds as soon as it is rendered.
- The player adds 1 to 2 ms to the audio device's delay.
- The release of a string follows some 10 ms and a block after its key comes up, as it is
  rendered only then. Winds, the organ and the plain tone stop at once.
- If the rendering falls behind, a release comes later. If it stops, notes fade out.

## Slurs

On the flute and the clarinet, hold a key and strike the next: it is slurred to, without a
new attack. One note sounds at a time.

| You | Hear |
|---|---|
| strike a key while another is held, or up to 15 ms after it came up | a slur to it |
| let it go, the one before still held | a slur back; tapped again and again, a trill |
| strike with no key held, or the same key again | a new attack |
| strike keys within 30 ms of each other | the last of them, with its attack |

`LiveEvent::Slurs(false)` lets each key sound by itself instead, several at once, and
`Slurs(true)` goes back.

On the guitar slurs are [hammer-ons and pull-offs](instruments/guitar.md#hammer-ons-and-pull-offs),
and off to begin with. Treat `Slurs(true)` like a pedal: send it, play, send `Slurs(false)`.

```rust
player.play(LiveEvent::Slurs(true));
player.play(LiveEvent::On(LiveNote::new(64))); // plucked
// A moment later, 64 still held:
player.play(LiveEvent::On(LiveNote::new(66))); // hammered on
player.play(LiveEvent::Off(66)); // pulled off, back to 64
```

| You | Hear while slurs are on |
|---|---|
| strike a key up to 4 semitones from one that is held, or up to 15 ms after it came up | a hammer-on or a pull-off on that string; the nearest key held counts |
| let it go, another key still held on its string | a pull-off or a hammer-on back to that; tapped again and again, a trill |
| strike a key farther away, or lower than the string goes | a pluck on another string |
| strike keys within 30 ms of each other, or the same key again | plucks |

The other strings ring on, so you can trill over a chord. Each key keeps its own gain and
emphasis. The string is the one the first key was plucked on.

The other instruments with live playing have no slurs.

## Events

| `LiveEvent` | Does |
|---|---|
| `On(LiveNote)` | strikes a key, with a `gain_db` and an `emphasis`. A note still sounding on it gives way |
| `Off(key)` | lets it go |
| `Pedal(PianoPedal)` | the piano's sustaining pedal; no half pedal yet, from 50 % on it is down |
| `Slurs(on)` | [slurs](#slurs). Flute and clarinet: on to begin with, a change lets all keys go. Guitar: off to begin with, a change leaves what sounds |
| `Gain(db)` | the gain of everything, also of what sounds already |
| `AllOff` | lets all keys go |
| `Silence` | stops everything within 10 ms |

Keys are MIDI keys, tuned by the [session](tracks.md#sessions-and-tuning). An emphasis is
taken to the nearest quarter.

## What you hear

- A note is the one [rendered whole](concepts.md#sounds), sample for sample, and so is its
  release. The harp leaves out the 14 ms of silence before its strings speak.
- Each note is at note loudness. Take about 9 dB off if eight may sound at once: above
  0.89 the gain dips to hold the peak.
- The pitch of a slur changes 12 to 28 ms after its key on the clarinet, 41 to 49 on the flute
  and 81 from C6 up. On the guitar it does some 10 ms and a block after the key; if the
  rendering is more than 50 ms behind, the key is plucked instead. A new attack takes [its own time](concepts.md#when-a-note-is-heard).
- There are no ornaments but those you play.
- A note lasts [a minute](concepts.md#time-and-length) at most.
- A key sounds the same each time it is struck.

## From MIDI

`LiveInput` of [`chiff-midi`](../crates/chiff-midi/README.md#played-live) turns the bytes of a
keyboard into events:

```rust
let mut input = LiveInput::new(&piano).gain_db(-9.0);
input.read(&bytes, |event| player.play(event));
```

On a guitar the sustaining pedal (controller 64) or a legato pedal (68) slurs while it is
down.
