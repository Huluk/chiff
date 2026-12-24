# tune-harp

The harp's recipe: `HarpKind::Folk` tuned to recordings of a folk harp. The
concert harp was fitted in Tontreffer and has no recipe.

Level: **fitted with throwaway scripts, then smoothed and rounded by hand.**
The constants in `crates/chiff/src/instrument/harp/folk.rs` come from the notes
this recipe measures; it measures chiff's own notes in the same way and compares
the two. It writes nothing into chiff.

## Data

| corpus | keys, strengths | licence |
|---|---|---|
| `vcsl-folk-harp` | 29, C2 to G♯6 in whole tones, 2 | CC0 |

Its files are named an octave below what they sound: `C1` is C2. Its two
microphones are apart from each other, so their powers are averaged.

## Stages

```sh
cargo run -p tune-harp --release -- fetch     # into the cache, 80 MB
cargo run -p tune-harp --release -- measure
cargo run -p tune-harp --release -- check     # chiff against the recordings
cargo run -p tune-harp --release -- emit --refit   # folk.tsv
```

For listening, and for a table of chiff's own partials:

```sh
cargo run -p tune-harp --release -- play out.wav folk 60:1500 48+55+64:3000
cargo run -p tune-harp --release -- chiff folk
```

## Method

- `chiff_tune::measure::plucked` takes each note's partials. Their levels 0.06,
  0.17, 0.5 and 1.2 s after the pluck are explained at once by strike point,
  fingertip, losses and body, robustly, with one gain per note and both
  strengths counting alike; partials below the noise count as "at most".
- The decay of the partials is then set to their loss over the first 15 dB, as
  the fundamentals fall fast at first and slower later.
- Body: a hill around 250 Hz takes away most of what the strings leave between
  130 and 400 Hz, some 5 to 9 dB.
- Knock: what sounds between the partials from 140 Hz to 1.1 kHz, its
  resonances read off the notes from F♯4 up, its level and fall compared on
  chiff's own notes.
- Brightness above 4 kHz in the bass is set by hand to the notes' bands.

## How close it comes

Mean error of partials 1 to 16, 60 ms after the pluck, each note levelled first,
on the notes it was fitted to; the two strengths of one string differ by 8 dB.

| chiff's | levels, softer | louder | losses, softer | louder |
|---|---|---|---|---|
| folk harp | 6.9 dB | 5.9 dB | 0.53 octaves | 0.48 octaves |
| concert harp | 8.6 dB | 7.0 dB | 0.66 octaves | 0.63 octaves |

## Where chiff differs

- One harp only: its single strings' quirks are smoothed away, but its body is
  this harp's.
- The fundamentals below C3 are some 10 dB stronger than recorded, so that low
  notes are heard at their pitch.
- Fundamentals fall evenly; recorded, they slow down after the first third of a
  second or so.
- The noise of finger and string above 5 kHz at the pluck is missing.
- No emphasis: chiff has none on the harp, though the two strengths would allow a
  fit.
