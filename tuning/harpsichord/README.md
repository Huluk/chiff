# tune-harpsichord

The harpsichord's recipe: chiff's harpsichord tuned to recordings. So far its
release (`Sound::Release`), how fast the damped strings fall and the noise of
the jacks falling back, and how fast the thud of key and jack fades at the
start of a note.

Level: **measured and checked, set by hand.** The constants in
`crates/chiff/src/instrument/harpsichord/release.rs` and the fade of the thud in
`body.rs` were read off these recordings with throwaway scripts and rounded; this
recipe measures the same again, and chiff's own sounds in the same way, and
compares the two. It writes nothing into chiff.

## Data

`vcsl-harpsichord` (`tuning/data/vcsl-harpsichord.tsv`): the Versilian Community
Sample Library, Versilian Studios LLC, CC0 1.0, only the files used, each
fetched alone at a fixed commit. The `singer` column holds the
instrument, `note` the key as it sounds and which held note belongs to
which release.

| instrument | releases |
|---|---|
| `french` | 28 |
| `unnamed` | 61 |
| `italian` (first stop) | 31 |
| `english` (Zuckermann kit, normal stop) | 27 |

The Flemish one's releases are left out: recorded from afar, it decays with its room.

The thud is read from the notes held, from C5 up, of all five.

Not fitted by any recipe: how the partials decay, how the tone swells in and how
loud the thud of key and jack is. They were fitted in Tontreffer, to the French, the Flemish and
the unnamed one of the same library, and have not changed since chiff took them over on
2026-12-20. The stops have a [recipe of their
own](../harpsichord-stops/README.md).

## Stages

```sh
cargo run -p tune-harpsichord --release -- fetch     # into the cache
cargo run -p tune-harpsichord --release -- measure
cargo run -p tune-harpsichord --release -- check     # chiff against the recordings
cargo run -p tune-harpsichord --release -- emit --refit   # release.tsv
```

`release.tsv` keeps the recordings' medians, for reading them without the
recordings. The table of `measure` (`measured/harpsichord/measured.tsv`
in the cache) has a line per release.

## Method

`chiff_tune::measure::release`:

- fall: each partial that stands 10 dB clear of the jacks, from 3 to
  18 dB below its peak, as the time to 1/e;
- noise: the first 0.25 s, only what lies clear of every partial, by
  octave from 60 Hz to 8 kHz, against the first 0.3 s of the same note
  held; the Italian one's first 50 ms, where the string is still held,
  do not count;
- medians of each instrument by region of the keyboard, then over the
  instruments, so that none counts for more by having more recordings.

chiff's fall is measured on a note let go after 0.4 s, its noise on one
let go after 8 s, when its strings have nearly died away.

`thud.rs`: the sound from 60 to 300 Hz, where a note from C5 up has only the
thud; the time to 1/e, from 2 to 12 dB below all the energy still to come,
over 0.4 s. The median over the notes of each instrument:

| instrument | notes | thud to 1/e |
|---|---|---|
| `italian` | 6 | 61 ms |
| `english` | 9 | 96 ms |
| `unnamed` | 18 | 104 ms |
| `french` | 7 | 135 ms |
| `flemish` | 7 | 148 ms |

chiff's follows the Italian one's: chosen by ear, see `inputs.toml`. Rooms
lengthen a thud, and how much of the others' is room cannot be told from these
recordings; none was made without a room.

## Where chiff differs

The thud: from G♯5 up the Italian one's is some 14 dB weaker against its note. Its
faint tail, 30 dB and more down after 0.2 s, is left out; at least part of it is
likely the room.

The fall around C5: 27 ms against 40 ms. The instruments' medians there
run from 16 to 47 ms. The tolerances are in `inputs.toml`.
