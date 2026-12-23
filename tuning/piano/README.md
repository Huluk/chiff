# tune-piano

The piano's recipe: chiff's piano tuned to recordings. So far its
release only (`Sound::Release`): how fast the damped strings fall, and
the noise of the action falling back.

Level: **measured and checked, set by hand.** The constants in
`crates/chiff/src/instrument/piano/release.rs` were read off these
recordings with throwaway scripts and rounded; this recipe measures the
same again, and chiff's own releases in the same way, and compares the
two. It writes nothing into chiff.

## Data

`vcsl-piano` (`tuning/data/vcsl-piano.tsv`): the Versilian Community
Sample Library, Versilian Studios LLC, CC0 1.0, only the files used, each
fetched alone at a fixed commit. The `singer` column holds the
instrument, `note` the key as it sounds and which held note belongs to
which release.

| instrument | releases | for |
|---|---|---|
| `steinway` (model B grand) | 99 | fall, noise |
| `kawai` (grand) | 84 | fall, noise |
| `knight` (upright) | 45 | noise |

The Yamaha upright is left out. Several strengths of a key are measured
for the fall; for the noise only those with the same note held.

## Stages

```sh
cargo run -p tune-piano --release -- fetch     # into the cache
cargo run -p tune-piano --release -- measure
cargo run -p tune-piano --release -- check     # chiff against the recordings
cargo run -p tune-piano --release -- emit --refit   # release.tsv
```

`release.tsv` keeps the recordings' medians, for reading them without the
recordings. The table of `measure` (`measured/piano/measured.tsv` in the
cache) has a line per release.

## Method

`chiff_tune::measure::release`:

- fall: each partial that stands 12 dB clear of what lies between them,
  from 3 to 13 dB below its peak, as the time to 1/e;
- noise: the first 0.25 s, only what lies clear of every partial, by
  octave from 60 Hz to 8 kHz, against the first 0.3 s of the same note
  held, from C4 up;
- medians of each instrument by region of the keyboard, then over the
  instruments, so that none counts for more by having more recordings.

chiff's fall is measured on a note let go after 0.4 s, its noise on one
let go after 8 s, when its strings have nearly died away.

## Where chiff differs

The fall around C1: 67 ms against 89 ms, the mean of the Steinway's and
the Kawai's, which are far apart. Above 4 kHz chiff's action is 12 dB
quieter: it has no noise there, and the recordings' is some 80 dB below
the note. The tolerances are in `inputs.toml`.
