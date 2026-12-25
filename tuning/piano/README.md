# tune-piano

The piano's recipe: chiff's piano tuned to recordings of four grands: its
notes softly to loudly, with the pedal up and down, and its release
(`Sound::Release`).

Level: **the tables of partials are fitted, the rest set by hand.** `tables`
rebuilds the tables of `crates/chiff/src/instrument/piano/tables.rs` from the
recordings. Those chiff ships were fitted by scripts that are not in the repository,
and approved by ear; the recipe never writes over them, and its own differ, see
[below](#the-tables). It measures the recordings and chiff's piano in the same
way and compares the two.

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
cargo run -p tune-piano --release -- tables    # fits chiff's tables
cargo run -p tune-piano --release -- emit --refit   # piano.tsv
```

`piano.tsv` keeps the recordings' values, for reading them without the
recordings. For listening:

```sh
cargo run -p tune-piano --release -- play out.wav down 60:2000:0.5 \
    48+55+64:3000 60:800/1200
```

A stroke is `keys:ms[:emphasis[:seed]]`; `800/1200` lets go after 800 of
1200 ms.

## The tables

`tables` (`src/fit/`, which the [upright](../upright/README.md) shares) starts
from the levels and falls of the recordings, renders chiff's notes with the
tables found so far, measures them as the recordings are and corrects the
tables by what they are off, in six rounds of some 5 s each. It keeps them as
`tables.rs` in the cache, for the hand to take over, and prints how they and
the shipped ones follow the recordings. On 2026-12-25:

| | levels off, median | falls off, median |
|---|---|---|
| shipped | 2.76 dB | 1.26 dB |
| fitted | 1.31 dB | 0.52 dB |

| table | off the shipped one, median | nine in ten within |
|---|---|---|
| `LEVEL` (dB) | 2.26 | 6.39 |
| `FAST` (logarithm) | 0.45 | 1.18 |
| `SLOW` (logarithm) | 0.21 | 0.69 |
| `REST` (dB) | 4.33 | 9.85 |
| `STRONG` (dB) | 0.67 | 2.28 |
| `GENTLE` (dB) | 1.65 | 2.98 |

- Levels: each partial 0.1 s after the strike against the whole note, the two
  Steinways counting twice.
- Falls: each piano's median curve by region and partial, notes that have sunk
  into the noise counted as below it; the mean of their slopes over the pianos;
  two falling parts fitted to it.
- Emphasis: how much more each partial rises than the note as a whole from one
  strength to the next. VCSL's Steinway is levelled, its strengths 0.5 dB
  apart, so nothing is scaled by the loudness.

The fitted tables have not been listened to.

## Method

- `chiff_tune::measure::plucked` takes each note's partials: level at twelve
  times, and a fall in two parts.
- Emphasis 0 is each piano's mezzo-forte, 1 its fortissimo, −1 its
  pianissimo; the note as a whole is as loud in chiff at any emphasis, only
  its timbre is taken over.
- Medians of each piano by register and octave, then means over the pianos,
  so that none counts for more by having more recordings.
- `chiff_tune::measure::release`: each partial that stands 12 dB clear, from
  3 to 13 dB below its peak, as the time to 1/e; the noise clear of every
  partial over the first 0.25 s, by octave, from C4 up, against the note
  held. chiff's fall is measured on a note let go after 0.4 s, its noise on
  one let go after 8 s, when its strings have nearly died away.

- `chiff_tune::measure::strike`: the level by band in the first 5, 15 and
  40 ms (`attack_`), and below the fundamental, from C4 up, over 0.6 s
  (`body_`).

## Where chiff differs

- Nothing of its body rings on below the fundamental: 0.1 to 0.6 s after the
  strike it is 14 to 55 dB quieter there than the recordings.
- Up to 4 dB brighter than the mean of the four between 700 Hz and 3 kHz;
  more only 60 dB and further below the note. chiff's piano of revision 1
  was 10 to 20 dB darker than they are above 2.8 kHz.
- Its partials beat by about 2 dB, the recorded ones by about 3.
- Emphasis −1 changes the partials 1.6 times as far as the recordings'
  pianissimo, 1 1.25 times as far as their fortissimo, by ear. The knock
  below 1 kHz changes by 4 dB, recorded hardly at all. The hammer's
  hit has no noise: recorded, the first milliseconds above 2 kHz are no louder
  than the partials after them. Below, a push on the soundboard fills most of
  what is missing there at a fortissimo.
- The knock of the hammer is 10 dB quieter in the treble, by ear: as loud as
  recorded it sounded like a snare drum.
- The fall let go around C1: 66 ms against 89 ms, the mean of two grands far
  apart. Above 4 kHz the action has no noise; the recordings' is some 80 dB
  below the note.

The choices by ear and the tolerances are in `inputs.toml`. `check`
compares emphasis −1 with 1.6 times the recorded change; `piano.tsv` keeps
the change as recorded. Emphasis 1 it compares with the recordings as they
are: despite the 1.25, chiff's notes measure about as far from mezzo-forte
as the recorded ones, on average.
