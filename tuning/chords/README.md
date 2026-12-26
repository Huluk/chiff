# tune-chords

The recipe of the chords and the key `chiff::arrange` finds for a melody
([chords for a tune](../../doc/planner.md#chords-for-a-tune)): the numbers in
`crates/chiff/src/arrange/chord_tables.rs`.

Level: **fitted**, but for Dorian, Mixolydian and chant, whose weights stand by
hand in `crates/chiff/src/arrange/chords.rs`; here only one number is fitted
that says how much those count against the notes in Dorian and Mixolydian.

## Data

Songs for voice and piano from the OpenScore Lieder Corpus, Mark Gotham, Peter
Jonas and the OpenScore volunteers, CC0, <https://github.com/OpenScore/Lieder>,
commit 38c5db510224d9facdc4b08d741fc788cfb58ea8: one key signature and one time
signature throughout, ending on the tonic.

| files | songs | composers | for |
|---|---|---|---|
| `train.txt`, `train.tsv` | 547 | 63 | fitting, and every choice made here |
| `test.txt`, `test.tsv` | 253 | 36 others | the last test alone |

**Nothing may be fitted to the test songs or chosen by them.**

`.tsv` names each song and its file in the corpus; songs that are not `counted`
have fewer than 8 clear chords and are not fitted to. `.txt` has a block for
each, in the same order, a blank line between them:

1. beats in a bar, divisions of a beat, tonic (0 to 11 from C);
2. where the bars start and the last one ends, in µs, a quarter note being
   500 000;
3. the composer's chord in each bar, or each half in 4/4, 2/2, 6/8 and 12/8:
   3 × root (0 to 11 from C) + 0 major or seventh, 1 minor, 2 diminished; -1
   where unclear;
4. from here on a line for each note of the voice: start, end, MIDI key.

These files were read from the scores by a script that is not kept here, so that
step cannot be repeated from the repository; all after it can.

## Stages

```sh
cargo run -p tune-chords --release -- cross          # about 2 minutes
cargo run -p tune-chords --release -- emit --refit   # writes chord_tables.rs
cargo run -p tune-chords --release -- check          # fits again and compares
cargo run -p tune-chords --release -- test           # the songs kept apart
```

`cross` scores each song by tables fitted without its composer, in six groups:
decide by it, not by `test`.

## Method

- The songs are read as `harmonize` reads a track, so that what is fitted is
  what chiff computes.
- The chords of a song are a chain (a linear conditional random field). The
  numbers are those that make the composers' chords likeliest, given the melody
  and the key, held near 0 as `inputs.toml` says. Unclear chords, and the few
  diminished ones that are not used, count as unknown.
- chiff takes the likeliest chord at each place, not the likeliest chain.
- The key is fitted apart, by the time each note sounds and by the last one.

## How good it is

The share of the bars or halves with singing where the triad is the composer's:

| | composers left out (`cross`) | songs kept apart (`test`) |
|---|---|---|
| always the tonic | 28.3 % | 30.2 % |
| Tontreffer's harmoniser, by hand | 42.4 % | 42.9 % |
| the left hand's hidden Markov model | 46.7 % (fitted to them) | 45.2 % |
| these tables | 52.1 % | 51.4 % |
| these tables, the key guessed | 51.7 % | 50.7 % |
| keys guessed | 476 of 547 | 227 of 253 |

The second and third row are the two finders this one replaced, on 2026-12-26.

## What was tried

By `cross`, or a sketch of it:

- Eight chords in major and seven in minor in place of 27: 3 % fewer right.
- Tables for each chord in place of each kind of chord: as good, and of no use
  for other modes. Steps for each pair of chords of a mode: 0.7 % more right,
  for some 3000 numbers in place of 217.
- The likeliest chain in place of the likeliest chord at each place: 1.5 %
  fewer.
- The note at the start of a bar, the longest one and those on the beat: 0.2 %
  more together, left out.
- Rests as ends of phrases, places in groups of four bars: nothing gained.
- The key fitted together with the chords, or by how well its chords go with the
  melody besides: no better.
