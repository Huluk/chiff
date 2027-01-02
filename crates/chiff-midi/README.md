# chiff-midi

Reads MIDI files into tracks for [`chiff`](https://crates.io/crates/chiff) to
play, and a [keyboard played live](#played-live). It takes the bytes of a file, opens none itself, and depends on chiff
alone.

It is not on crates.io yet. From Rust take both from the repository:

```sh
cargo add --git https://github.com/Huluk/chiff chiff chiff-midi
```

```rust
let file = chiff_midi::read(&bytes)?;
for part in &file.parts {
    match part.instrument() {
        Some(instrument) => {
            let track = part.track(instrument);
            timeline.add(Part::track(&session, &track)?)?;
        }
        None => { /* chiff has not this one: leave it out, or choose */ }
    }
}
```

`part.track(instrument)` takes any instrument. What it gives is an ordinary
`Track`, to change before it is added. To hear a file:

```sh
cargo run --release -p chiff-midi --example render_midi -- IN.mid OUT.wav [led]
```

Through C, Dart and JavaScript see
[MIDI files](https://github.com/Huluk/chiff/blob/main/doc/dev/json.md#midi-files).

## Played or written

A file recorded from a player says how hard each key was struck, and so how loud
a melody is over its chords. `MidiPart::track` keeps that: every note sounds at
its own level (`Lead::Equal`).

A score written out by a notation program often has one velocity throughout. Its
melody then drowns in its chords. For such a file let the highest notes lead:

```rust
track.style = Style::Harmony(Lead::Highest);
```

The other notes of a chord are then 9 to 15 dB softer, on the bowed cello 6 dB. A part given to a
cello may hold only [what one cello can](https://github.com/Huluk/chiff/blob/main/doc/instruments/cello.md#two-notes-at-once). Each part is led by
itself: where the two staves of a piano are two parts, put the notes of the lower
one into the track of the upper, with `Hand::Lower`.

## What is read

- **Files** of format 0 and 1, timed in ticks to a quarter or in frames of a
  film. Format 2, tunes independent of each other, and files of more than a day
  are refused, as is a file that breaks the format.
- **Parts**: a part for each track, channel and program in it, and on channel
  10, the percussion's, for each key.
- **Instruments** of General MIDI that chiff has: the acoustic pianos (programs
  1 and 2, counted from 1 as its lists do), the harpsichord (7), the church
  organ (20), the nylon and the steel guitar (25, 26), the harp (47), the
  clarinet (72), the piccolo (73) and the flute (74); of the percussion the
  claves (75), the metronome's click and its bell (33, 34). Nothing stands in
  for another.
- **Velocity**: 40 log10 of it against 80, in dB, so 127 is +8 dB and 40 −12 dB.
  General MIDI leaves this to the synthesiser: the curve is the one it has for
  the volume, and that 80 is mezzo-forte is by judgement, as MuseScore writes
  it. The piano, the guitar, the harp, the flute and the clarinet play a note more
  strongly the louder it is, by `improvise::emphasis_for`. The organ and the
  harpsichord sound as loud however their keys are struck.
- **Volume and expression** (controllers 7 and 11), by the same curve
  against their defaults, 100 and 127, as they stand where a note starts.
- **The pedal** (64), to the nearest 10 %; heard on the piano, where 64 is the
  [half pedal](../../doc/instruments/piano.md#pedal). Live it is down from 64 on.
- **The pitch wheel** as it stands where a note starts, with its range. A note
  bent is off the session's tuning.
- **The tempo**, and from the metre where the bars start (`MidiFile::bars`), as
  `chiff::arrange` takes them.

Not heard, as chiff has nothing of the kind: a bend or a swell while a note
sounds, the soft and the sostenuto pedal, pressure, panning, effects, other
sounds of a synthesiser, and most percussion. A note of more than a minute ends
there.

## Played live

`LiveInput` reads what a MIDI keyboard sends, for a player of chiff's to
[play at once](https://github.com/Huluk/chiff/blob/main/doc/live.md):

```rust
let (live, mut player) = Live::new(&session, &instrument)?;
let mut input = LiveInput::new(&instrument).gain_db(-9.0);
input.read(&bytes, |event| player.play(event));
```

It takes the bytes as your MIDI library gives them, and opens no device. Read are the
keys, the sustaining pedal, volume and expression, which are heard on notes that sound
already, the messages that end all notes, and the two modes for one note at a time, which
[slurs the flute and the clarinet](https://github.com/Huluk/chiff/blob/main/doc/live.md#slurs),
and for several. On a guitar the sustaining pedal or a legato pedal (68), held down, makes
[hammer-ons and pull-offs](https://github.com/Huluk/chiff/blob/main/doc/live.md#slurs)
instead. Velocity is as loud as above. The pitch wheel,
a change of the program and the clock are left out. It listens on all channels, or on one:
`LiveInput::channel`.

[chiff-play](https://github.com/Huluk/chiff/blob/main/crates/chiff-play/README.md) is a program that does all of it.

## Licence

MIT (`LICENSE-MIT`).
