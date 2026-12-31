# Guitar

An archtop, a western flat-top or a classical guitar, plucked or strummed.

```rust
let steel = Instrument::Guitar(Guitar::default());
let nylon = Instrument::Guitar(Guitar::default().kind(GuitarKind::Classical));
```

- **Plays**: notes, [chords](../articulation.md#chords) as strums,
  [runs](#hammer-ons-and-pull-offs), tracks of strums, melodies and harmonies. Chiff can
  make up a [bass and broken chords](../arranging.md#fingerstyle-guitar) under its tune.
  No tonguing.
- **Length**: a string rings for its length, then a hand stops it and the body rings
  out, over 400 ms.

| Option | Values | Default |
|---|---|---|
| `kind` | `ArchTop` (steel), `FlatTop` (steel), `Classical` (nylon) | `FlatTop` |
| `attack` | `Pick`, `Finger` | a finger for a note; for a strum a pick on steel, the thumb on nylon |

A note is played on the string where it lies lowest on the neck, a chord from the highest
note down, one to a string, or where a hand would grip it without skipping a string. The strings are tuned E2 A2 D3 G3 B3 E4; below E2 a string
is tuned down.

## Hammer-ons and pull-offs

A slurred note is played by the left hand alone, on the string that sounds: up it is a
hammer-on, down a pull-off. In a [run](../articulation.md#steps-of-a-run):

```rust
let ms = Micros::from_millis;
let lick = Run::new(
    Instrument::Guitar(Guitar::default()),
    vec![
        Step::note(110.0, ms(250)),
        Step::joined(123.47, ms(250), Join::Slur), // hammered on
        Step::joined(110.0, ms(500), Join::Slur),  // pulled off
    ],
);
```

- Only `Join::Slur` slurs. `Join::Auto` plucks every note anew.
- A slurred note is softer and duller than a plucked one, and a long chain of slurs dies
  away. The wider a slur, up to three semitones, the stronger.
- Notes slurred together stay on one string, the one where the lowest of them lies lowest
  on the neck. Any interval is played, also one no hand could reach.
- A note stops where the next is plucked, also on another string.
- After the last note the string rings out over 400 ms, longer than a short rest at the
  end of the run.
- A run has no emphasis.

In a [track](../tracks.md), a melody or a harmony:

```rust
let note = |key, start, length| TrackNote::new(Pitch::Key(key), ms(start), ms(length));
let events = vec![
    Event::Note(note(64, 0, 250)),
    Event::Note(note(66, 250, 250).join(Join::Slur)), // hammered on
    Event::Note(note(64, 500, 500).join(Join::Slur)), // pulled off
];
let track = Track::new(Instrument::Guitar(Guitar::default()), Style::Melody, events);
```

- A slurred note needs one of another pitch that ends where it starts, give or take
  15 ms; in a harmony the nearest in pitch of the same `Hand`. Else it is
  [`Unsupported { .., Slur }`](../errors.md#unsupported).
- Each note keeps its own `gain_db`, `weight` and `emphasis`. At 0 dB a slurred note is as
  much softer than its pluck as on a guitar.
- Notes slurred together last 60 s at most.
- [Ornaments](../arranging.md#playing) are slurred by themselves.

## Palm mutes

The palm of the plucking hand rests on the strings beside the bridge: short, dull notes
for rhythm playing. Each note and each chord says for itself how firmly:

```rust
let guitar = Instrument::Guitar(Guitar::default().attack(GuitarAttack::Pick));
let chug = Chord::new(guitar, vec![82.41, 123.47, 164.81], ms(250)) // E2 B2 E3
    .palm_mute(PalmMute::USUAL);
```

In a [track](../tracks.md), two muted strokes and an open one:

```rust
let power = |start, length| {
    TrackChord::new([40, 47, 52].map(Pitch::Key).to_vec(), ms(start), ms(length))
};
let events = vec![
    Event::Chord(power(0, 250).palm_mute(PalmMute::USUAL)),
    Event::Chord(power(250, 250).palm_mute(PalmMute::USUAL)),
    Event::Chord(power(500, 1000)),
];
let track = Track::new(guitar, Style::Strums, events);
```

| `PalmMute` | Sounds |
|---|---|
| `OFF`, 0 % | open, the default |
| `percent(25)` | a light palm: the notes still ring, but shorter |
| `USUAL`, 50 % | as guitarists usually mute |
| `FIRM`, 100 % | as the firmest do: low notes thump, high ones hardly sound |

- `Note`, `Chord`, `TrackNote` and `TrackChord` have it. Runs and
  [live notes](../live.md) are played open.
- High notes are shortened the most. Palm mutes are mostly played on the low strings.
- A muted note is struck as strongly as an open one, so it is softer: at 50 % by 5 dB on the
  low strings, by 11 dB at E5.
- In `Style::Strums` a palm that comes down stops all strings that still ring, also those the
  muted stroke does not strike. In a melody and a harmony the other notes ring on, as over a
  bass muted by itself.
- A [slurred](#hammer-ons-and-pull-offs) note sounds under the palm of the note it is slurred
  to, whatever its own.
- On any other instrument it is [`Unsupported { .., PalmMute }`](../errors.md#unsupported).

## Strums

`Direction::Rising` is the down-stroke, from the lowest string, `Falling` the up-stroke.

- With a pick a down-stroke over six strings takes 44 ms, speeding up as it goes. An
  up-stroke is a fifth faster.
- With the thumb it takes about 20 ms a string.
- A stronger stroke is a little faster.

Leave room for the strum in the chord's length, or it is
[`InvalidSpread`](../errors.md#invalidspread). `Chord::natural_offsets` gives the starts.

## Emphasis

`Note::emphasis` is how strongly a string is plucked, from −1 to 1. It changes the
[tone, not the level](../articulation.md#emphasis): a gentle pluck is duller, a strong
one brighter, by 7 dB at 1 kHz.

## Note ends

A hand stops the string within some 80 ms, and the body rings out. The hand itself is
barely heard. In a track of `Style::Strums` each string rings until it is struck again or
its stroke ends ([strums in a track](../tracks.md#single-and-strums)).

## Notes over a ringing string

In a melody or a harmony a note may be plucked up to 2 ms sooner or later than written, so
that a string still ringing, or just let go, does not cancel it: C4 over a low C, for
example, or E4 right after D♯4. That is too little to be heard as timing.

## Seed

Seed 0 is the middle of all that varies. Any other seed draws a stroke of its own: its
speed, the gaps, the level of each string, where the hand plucks. In a run each note is
plucked its own way. Loudness and length stay. For strums that differ use [`Variation::PerSound`](../tracks.md#variation).

Fitted to recordings named in the [credits](../../CREDITS.md);
[how it is built](../dev/instruments/guitar.md).
