# tune-piano

The piano's recipe: chiff's piano tuned to recordings of four grands: its
notes softly to loudly, with the pedal up and down, and its release
(`Sound::Release`).

Level: **the partials' tables fitted here, the release and the pedal set by
hand.** The tables in `crates/chiff/src/instrument/piano/tables.rs` come
from the notes this recipe measures. It fits them again and compares them with
chiff's, reached through `chiff::tuning::piano`; it also measures chiff's own
notes in the same way as the recordings. It writes nothing into chiff.

## Data

| corpus | piano | for | licence |
|---|---|---|---|
| `iowa-piano` | Steinway B, 3 strengths | notes, emphasis | free, no restrictions |
| `vcsl-piano` | Steinway B, 3 strengths | notes, emphasis, pedal, release | CC0 |
| | Kawai grand, 4 strengths | notes, emphasis, release | CC0 |
| | Knight upright | noise of the release | CC0 |
| `salamander` | Yamaha C5, 16 strengths | notes, emphasis | CC BY 3.0 |

The `singer` column holds the piano, `note` what the file holds and the
key as it sounds: `note` and `held` a note with the pedal up, `pedal` one
with it down, `release` a key let go, whose noise is measured against the
`held` note of the same key and strength.

## Stages

```sh
cargo run -p tune-piano --release -- fetch     # into the cache, 1 GB
cargo run -p tune-piano --release -- measure
cargo run -p tune-piano --release -- check     # chiff against the recordings
cargo run -p tune-piano --release -- emit --refit   # piano.tsv
cargo run -p tune-piano --release -- tables    # those of piano.tsv, as Rust
```

`piano.tsv` keeps the recordings' values, for reading them without the
recordings, and the tables fitted, `table.<name>.<key>.<partial>`. To take
these over, put what `tables` prints in place of the constants in
`piano/tables.rs`, keeping their comments, and raise the piano's `revision`.
For listening:

```sh
cargo run -p tune-piano --release -- play out.wav down 60:2000:0.5 \
    48+55+64:3000 60:800/1200
```

A stroke is `keys:ms[:emphasis[:seed]]`; `800/1200` lets go after 800 of
1200 ms.

## Method

- `chiff_tune::measure::plucked` takes each note's partials: level at twelve
  times, and a fall in two parts.
- Emphasis 0 is each piano's mezzo-forte, 1 its fortissimo, −1 its
  pianissimo; the note as a whole is as loud in chiff at any emphasis, only
  its timbre is taken over.
- Medians of each piano by register and octave, then means over the pianos,
  so that none counts for more by having more recordings.
- The knock, `src/knock.rs`: what sounds more than 45 Hz from any partial in the
  first 50 ms, by octave, against the note's first 0.3 s; from G3 up, where
  the partials leave room. Partials that start abruptly spill into it, so it
  is the most the knock can be.
- `chiff_tune::measure::strike`: the level by band in the first 5, 15 and
  40 ms (`attack_`), and what sounds below the fundamental, from C4 up, over
  0.6 s (`body_`).
- `chiff_tune::measure::release`: each partial that stands 12 dB clear, from
  3 to 13 dB below its peak, as the time to 1/e; the noise clear of every
  partial over the first 0.25 s, by octave, from C4 up, against the note
  held. chiff's fall is measured on a note let go after 0.4 s, its noise on
  one let go after 8 s, when its strings have nearly died away.

### The tables

`src/tables.rs`, for ten keys and twelve partials:

- Of each piano, the median of the notes and partials around each place,
  weighted by how near they lie; then the mean over the pianos, in the levels
  the two Steinways B twice, smoothed over the keys.
- Level: at 0.1 s against the note, at mezzo-forte. Up to C4 without the
  partials that the hammer's place leaves out, as chiff makes those gaps
  itself. Falls: of the louder layers, whose partials stand clear for longer.
- Emphasis: how the partials change from mezzo-forte to fortissimo and to
  pianissimo, against the lowest ones; never less for a higher partial.
- Three rounds of correction: chiff's notes are rendered by the tables,
  measured as the recordings are, and 0.8 of what they miss is added to
  the levels and the losses.

What the fit gives lies, by the median, 0.3 dB from chiff's levels and 2 %
from its losses; by at most 3 dB, and in one place, the 8th partial at G♯1, a
factor of 1.8. From the measurements of the first fit the scripts it was made
with gave chiff's tables to the last digit, and from today's measurements they
give what this recipe does before its corrections. What differs is the Kawai,
then measured as if an octave lower, and chiff itself, changed since.

Another fit, that of the [upright](../upright/README.md), tried on the grands
on 2026-12-26: its tables lie 2.4 dB from these in the levels, by the median.
chiff's notes by them follow the recordings' levels more closely, by register
and octave 2.2 dB off on average against 3.4, but not their losses (16 % against
15 %). It was not taken over.

## Where chiff differs

- Below the fundamental its case is within 5 dB of the recordings up to 60 ms
  after the strike and within 3.5 dB up to 0.25 s, then dies away sooner: at
  0.4 s it is 9 to 12 dB quieter, over 50 dB below the note.
- Up to 4 dB brighter than the mean of the four between 700 Hz and 3 kHz;
  more only 60 dB and further below the note. chiff's piano of revision 1
  was 10 to 20 dB darker than they are above 2.8 kHz.
- Its partials beat by about 2 dB, the recorded ones by about 3.
- Emphasis −1 changes the partials 1.6 times as far as the recordings'
  pianissimo, 1 1.25 times as far as their fortissimo, by ear. The hammer's
  hit has no noise: recorded, the first milliseconds above 2 kHz are no louder
  than the partials after them. Below, a push on the soundboard fills most of
  what is missing there at a fortissimo.
- The knock of the hammer is noise from 120 Hz to 1.5 kHz and, from about C5
  up, the ringing of the case below 500 Hz: the resonances fitted to the
  uprights, falling 2.5 times as fast. By ear it is rather too quiet than too loud: from G5 up 1 to
  4 dB quieter than recorded below 500 Hz, and above, where the noise alone
  sounded like a snare drum when as loud as recorded, 11 dB around 700 Hz,
  6 dB around 1.4 kHz and 3 dB around 2.8 kHz. Below G5 it is by the most
  6 dB quieter between 120 Hz and 4 kHz.
- Struck hard, the knock still grows by up to 7 dB more than recorded between
  250 Hz and 1.5 kHz, through the hammer's hit and the partials that spill
  into it.
- The fall let go around C1: 66 ms against 89 ms, the mean of two grands far
  apart. Above 4 kHz the action has no noise; the recordings' is some 80 dB
  below the note.
- The dampers of the bass land at once; recorded, on one of the grands, they take
  about 0.1 s.

Not fitted here: how stiff the strings are follows a Steinway D (Jaatinen and
Pätynen 2022). Which keys have a damper was read off the releases of the Steinway B
and the Kawai of `vcsl-piano`.

The choices by ear and the tolerances are in `inputs.toml`. `check` compares
emphasis −1 with 1.6 times the recorded change; `piano.tsv` keeps all as
recorded. Emphasis 1 it compares with the recordings as they are: despite the
1.25, chiff's notes measure about as far from mezzo-forte as the recorded
ones, on average.
