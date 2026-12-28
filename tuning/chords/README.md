# tune-chords

The recipe of the chords and the key `chiff::arrange` finds for a melody
([chords for a tune](../../doc/dev/arranging.md#chords-for-a-tune)): the numbers in
`crates/chiff/src/arrange/chord_tables.rs`.

Level: **fitted**, but for Dorian, Mixolydian and chant, whose weights stand by
hand in `crates/chiff/src/arrange/chords.rs`; here only one number is fitted
that says how much those count against the notes in Dorian and Mixolydian. What
tells a Dorian key from minor stands by hand too.

## Data

Songs for voice and piano from the OpenScore Lieder Corpus, Mark Gotham, Peter
Jonas and the OpenScore volunteers, CC0, <https://github.com/OpenScore/Lieder>,
commit 38c5db510224d9facdc4b08d741fc788cfb58ea8: one key signature and one time
signature throughout, ending on the tonic.

| files | songs | composers | for |
|---|---|---|---|
| `train.txt`, `train.tsv` | 547 | 63 | fitting, and every choice made here |
| `test.txt`, `test.tsv` | 253 | 36 others | the last test alone |

Tunes with chord symbols, one version of each, none of them in both sets:

| files | folk | popular | hymns | for |
|---|---|---|---|---|
| `sheets-train.txt`, `sheets-train.tsv` | 224 | 117 | 16 | as `train`, but the 150 from PDMX only for `cross` |
| `sheets-test.txt`, `sheets-test.tsv` | 112 | 58 | 7 | as `test` |

- `psa/ID.xml`: the Public Domain Song Anthology, David Berger and Chuck
  Israels, 2020, CC0, <https://doi.org/10.18130/V3/C4RD06>; the file is
  <https://dataverse.lib.virginia.edu/api/access/datafile/ID>. Its traditional
  chords are read, not its modern ones. Its folk songs, hymns, carols and
  parlour songs are `folk`, those of Tin Pan Alley, ragtime and jazz
  `popular`.
- `pdmx/NAME.xml`: from PDMX, Phillip Long, Zachary Novack, Taylor
  Berg-Kirkpatrick and Julian McAuley, 2024, CC BY 4.0,
  <https://doi.org/10.5281/zenodo.15571083>, the score in `NAME.mxl` of its
  archive; only scores their makers gave as CC0, and of these only traditional
  tunes and those long in the public domain, picked by title. Some names are
  garbled in PDMX. They are scored, not fitted to: see [PDMX](#pdmx).

They are drawn by `split` from the 621 of `candidates.tsv`, which were picked by
hand:

- Versions of a tune are found by rows of 8 notes they share, in any key, and by
  their titles; one is kept.
- A third of the tunes of each kind is for the test, by a hash of the file's
  name. None is there that is in `train.txt`, and none in `sheets-train` that is
  in `test.txt`.
- The melodies of `apart.tsv`, 20 songs Tontreffer brings along, are in neither:
  they are to look at what is found.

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

In the sheets a chord counts that lasts over half the bar or half bar. The files
of the Lieder were read by a script that is not kept here, so that step cannot
be repeated from the repository.

### More tunes

1. Pick scores of a permissive licence and list them as in `candidates.tsv`,
   with `folk`, `popular` or `hymn` as their set; mode, metre and `counted` may
   be empty.
2. `read LIST.tsv SCORES` reads them from the directory `SCORES`, writes their
   notes and chords beside the list, fills in its columns and drops those of no
   use here.
3. `split LIST.tsv` adds the tunes that are new to the sheets. Those already
   there stay where they are, so that no test song is ever fitted to.
4. Add the list to `candidates.tsv` and its source to `CREDITS.md`, then
   `emit --refit`.

To draw the sheets anew, remove both and give `split` all of `candidates.tsv`,
read from the scores.

## PDMX

The tables are not fitted to the tunes from PDMX (`pdmx` in `inputs.toml`),
though that would find a few more chords. In `cross`:

| | with PDMX | without | PDMX adds |
|---|---|---|---|
| folk, all | 75.1 % | 74.1 % | +1.0 |
| folk, major | 79.4 % | 78.4 % | +1.0 |
| folk, minor | 63.5 % | 62.1 % | +1.4 |
| folk, key guessed | 75.3 % | 73.5 % | +1.8 |
| hymns | 72.1 % | 71.5 % | +0.6 |
| popular | 55.2 % | 55.5 % | -0.3 |
| Lieder | 51.3 % | 51.7 % | -0.4 |

We think that fitting to PDMX would put no licence obligation on users of
chiff: the scores are CC0, CC BY 4.0 is the licence of the collection, and chiff
would hold only numbers fitted to a few hundred of its scores. For now we ship
without it all the same: that makes the licences completely clear, as all that
`chiff::arrange` is fitted to is CC0 or in the public domain, and little is
lost.

The tunes from PDMX stay in `cross` and `test`, where they are most of the folk
tunes and all of the hymns. To fit to them, set `pdmx` to 1.

## Stages

```sh
cargo run -p tune-chords --release -- cross          # a quarter of an hour
cargo run -p tune-chords --release -- emit --refit   # 1 to 2 minutes; writes chord_tables.rs
cargo run -p tune-chords --release -- check          # fits again and compares
cargo run -p tune-chords --release -- test           # the songs kept apart
cargo run -p tune-chords --release -- keys           # the key of a tune, by mode
cargo run -p tune-chords --release -- read LIST.tsv SCORES
cargo run -p tune-chords --release -- split LIST.tsv
```

`cross` scores each song by tables fitted without its composer, in six groups:
decide by it, not by `test`. A tune of the sheets counts as a composer of its
own.

## Method

- The songs are read as `track_chords` reads a track, so that what is fitted is
  what chiff computes.
- The chords of a song are a chain (a linear conditional random field). The
  numbers are those that make the composers' chords likeliest, given the melody
  and the key, held near 0 as `inputs.toml` says. Unclear chords, and the few
  diminished ones that are not used, count as unknown.
- How well a note goes with a chord is a table for each kind of chord, by the
  steps above its root, and one for each chord of a mode, by the degree of the
  scale, held near 0 so that it says only what the first does not.
- A folk tune and a hymn count 3 times, so that the many Lieder do not drown
  them, those from PDMX not at all. Dorian and Mixolydian tunes are scored, not fitted to.
- chiff takes the likeliest chord at each place, not the likeliest chain.
- The key is fitted apart, by the time each note sounds and by the last one.

## How good it is

The share of the bars or halves with singing where the triad is the one written,
in `cross` and, after it, in `test`:

| | Lieder | folk | popular | hymns |
|---|---|---|---|---|
| fitted to the Lieder alone, without scale degrees | 52.1 %, 51.4 % | 71.1 %, 68.8 % | 52.3 %, 47.1 % | 69.8 %, 67.5 % |
| these tables | 51.7 %, 51.0 % | 74.1 %, 69.7 % | 55.5 %, 50.9 % | 71.5 %, 69.6 % |
| these tables, the key guessed | 51.1 %, 50.1 % | 73.5 %, 69.3 % | 55.5 %, 50.9 % | 71.5 %, 73.9 % |
| keys guessed, `test` | 229 of 253 | 104 of 112 | 58 of 58 | 6 of 7 |

The first row is what was shipped before; its hymns are one or two more. `cross`
was run when the fit still ended a little early, which moved the scores by 0.2 %
at most in `test`.

In `test`, the songs in major and minor, Tontreffer's harmoniser, by hand, has
42.9 % of the Lieder, 70.6 % of the folk tunes (these tables 70.2 %) and 47.2 %
of the popular songs. It was not told where phrases end, which it can use. In
major folk tunes it is a little better (76 % against 75 %), in minor these
tables are (58 % against 55 %).

### The key of a tune

`chiff::arrange::key` adds to the table of keys [four rules by
hand](../../doc/dev/arranging.md#chords-for-a-track), with their numbers in
`inputs.toml`. `keys` counts the songs whose key is the one written:

| | songs | no signature | with theirs | found in Dorian |
|---|---|---|---|---|
| fitted to, and PDMX: major | 687 | 645 | 673 | 1 |
| minor | 203 | 166 | 183 | 5 |
| Dorian | 4 | 2 | 2 | 2 |
| Mixolydian | 10 | 0 | 0 | 0 |
| kept apart: major | 337 | 322 | 332 | 1 |
| minor | 88 | 70 | 78 | 5 |
| Dorian | 2 | 0 | 1 | 0 |
| Mixolydian | 3 | 0 | 0 | 0 |

The rules were chosen by the first four rows. A signature of 0 is passed over where
the songs, moved to C major or A minor, have it rightly in 38 of the 890 in major and
minor, and where they are moved a tone up from there, so that it is wrong, in 875.
That is why no other signature is doubted: the key guessed instead of a right one is
always wrong.

The lean of few notes to the first changes none of these. From the first notes alone of
the 890 songs in major and minor, the key is found in:

| notes | 1 | 2 | 3 | 4 | 5 | 6 |
|---|---|---|---|---|---|---|
| with the lean | 161 | 278 | 371 | 465 | 500 | 488 |
| without | 102 | 254 | 347 | 452 | 493 | 491 |

A stronger one finds fewer from 3 notes on, as only a quarter of the songs start on the
tonic.

Tried and left out: Mixolydian among the keys of a signature, by the table of major
with its sevenths changed over. It found 7 of the 10 and took 25 more songs in major
for another key.

## What was tried

By `cross`, or a sketch of it:

- Eight chords in major and seven in minor in place of 27: 3 % fewer right.
- With the Lieder alone, tables for each chord in place of each kind of chord:
  as good, and of no use for other modes. Beside them, and with the sheets,
  those now used: 1.6 % more of the folk tunes. Steps for each pair of chords of
  a mode: 0.7 % more right, for some 3000 numbers in place of 217; with the
  sheets 0.5 % and 0.1 %.
- The likeliest chain in place of the likeliest chord at each place: 1.5 %
  fewer.
- The note at the start of a bar, the longest one and those on the beat: 0.2 %
  more together, left out.
- Rests as ends of phrases, places in groups of four or eight bars, the last
  four bars, what is sung in the places beside: at most 0.3 % more of the folk
  tunes for the first three, 0.7 % for the last and 0.2 % beside the scale
  degrees.
- The key fitted together with the chords, or by how well its chords go with the
  melody besides: no better.
