# tune-piano

The piano's recipe: chiff's piano tuned to recordings of four grands: its
notes softly to loudly, with the pedal up and down, and its release
(`Sound::Release`).

Level: **fitted with throwaway scripts, the release and the pedal set by
hand.** The tables in `crates/chiff/src/instrument/piano/tables.rs` come
from the notes this recipe measures, corrected in four rounds by what
chiff's own notes measured; it measures chiff's in the same way and
compares the two. It writes nothing into chiff.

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
```

`piano.tsv` keeps the recordings' values, for reading them without the
recordings. For listening:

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
- `chiff_tune::measure::release`: each partial that stands 12 dB clear, from
  3 to 13 dB below its peak, as the time to 1/e; the noise clear of every
  partial over the first 0.25 s, by octave, from C4 up, against the note
  held. chiff's fall is measured on a note let go after 0.4 s, its noise on
  one let go after 8 s, when its strings have nearly died away.

## Where chiff differs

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
