# tune-piano-pedal

The recipe of the piano's half pedal: how a note falls once its key is up, its damper only
brushing the strings.

Level: **fitted** at 50 %, a guess everywhere between 25 and 75 % but there. `check` compares the
fit with `HALFWAY` in `crates/chiff/src/instrument/piano/strings.rs`, which is set from
`halfway.tsv`.

## Data

| corpus | used for | licence |
|---|---|---|
| Dataset for Analysing Effects of Piano Pedalling Techniques, Beici Liang, 2017 | single notes of a Yamaha Disklavier grand with the pedal at 64, 96 and 127 of 127, every fourth key at three strengths | CC BY 4.0 |

- The instrument plays from MIDI: each key is held for 1 s, and the pedal comes up 1 s
  after it. So there is 1 s of every note under the pedal alone.
- One file of 0.7 GB, and its score.
- One grand. How far its pedal travels before the dampers lift is its own; that 64 of 127 is half
  a pedal on others too is a guess.

## Stages

```sh
cargo run -p tune-piano-pedal --release -- fetch     # into the cache
cargo run -p tune-piano-pedal --release -- measure   # half a minute
cargo run -p tune-piano-pedal --release -- check
cargo run -p tune-piano-pedal --release -- emit --refit   # halfway.tsv
cargo run -p tune-piano-pedal --release -- report    # chiff's own notes
cargo run -p tune-piano-pedal --release -- listen FOLDER   # WAV files
```

`listen` writes the same notes as recorded, as chiff plays them, one after the other, and a
phrase with the pedal up, halfway and down.

## Method

1. Find each note's partials up to the 12th, and their levels from 0.1 s before its key comes up
   to 0.9 s after.
2. Take from that the same strike's with the pedal all the way down. What is left is what
   the dampers take.
3. The middle over the partials and strengths of the keys within four semitones of
   each of five.
4. Fit a fall in two parts to it: one at `fast` per s, the share `rest` at `slow`.
   `slow` is at least a quarter of `fast`: in the bass the second there is does
   not tell the two apart.

## What the dampers take

In dB, so long after the key comes up:

| pedal | around key | 0.1 s | 0.3 s | 0.5 s | 0.88 s |
|---|---|---|---|---|---|
| 50 %, recorded | 32 | −1 | −3 | −5 | −8 |
| 50 %, chiff | 32 | −1 | −4 | −6 | −9 |
| 50 %, recorded | 44 | −3 | −5 | −9 | −14 |
| 50 %, chiff | 44 | −3 | −7 | −10 | −15 |
| 50 %, recorded | 56 | −6 | −12 | −17 | −25 |
| 50 %, chiff | 56 | −6 | −12 | −17 | −25 |
| 50 %, recorded | 68 | −7 | −14 | −21 | −23 |
| 50 %, chiff | 68 | −6 | −13 | −19 | −26 |
| 50 %, recorded | 80 | −5 | −13 | −19 | −26 |
| 50 %, chiff | 80 | −6 | −14 | −19 | −28 |

At 96 of 127 the recordings are as with the pedal all the way down, to 1 dB. So chiff takes
75 % and more as `DOWN`.

`measure` prints the recordings' rows, `report` chiff's, also at 30, 40 and 60 %.

## What is a guess

- Everything between 25 and 75 % but 50 %: no recording is there.
- That up to 25 % the dampers damp fully.
- The fall later than 0.9 s after the key.
- The upright: it is pedalled as the grand.
