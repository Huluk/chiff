# tune-harpsichord-stops

The recipe of the harpsichord's stops: where the quills of each pluck the
strings, how much sooner the pads of the lute stop let each partial die
away, how loud the stops are against each other, how two 8′ strings add up
and how much treble each stop has.

Level: **measured and checked, set by hand.** The constants in
`crates/chiff/src/instrument/harpsichord/` (`stops.rs`, and `PADS`,
`PADS_ACROSS` and `BRILLIANT` in `mod.rs`) were read off these recordings
and rounded; this recipe measures all of it again
and compares it with chiff's. It writes nothing into chiff.

## Data

Only choirs recorded alone tell one stop from another. The `singer` column
of the manifests holds the instrument and its choir.

| choir | stop | instrument | licence |
|---|---|---|---|
| `flemish` | back 8′ | Versilian Community Sample Library, "Low" | CC0 |
| `english` | back 8′ | the same, Zuckermann kit, "Normal" | CC0 |
| `italian` | back 8′ | the same, first stop | CC0 |
| `barton-left` | back 8′ | Thomas Barton, 1709, University of Edinburgh | CC BY 4.0 |
| `barton-right` | front 8′ | the same | CC BY 4.0 |
| `barton-both` | both 8′ together | the same | CC BY 4.0 |
| `baillon-upper` | front 8′ | Luigi Baillon, 1755, University of Edinburgh | CC BY 4.0 |
| `flemish-4` | 4′ | Versilian Community Sample Library, "High" | CC0 |
| `english-lute` | lute | the strings of `english`, muted | CC0 |

Not used: the French and the unnamed one of the Versilian library, whose
registration is not stated; Baillon's lower manual, whose even partials
stand 5 to 7 dB too high for an 8′ alone, so its 4′ was most likely drawn.
Barton and Baillon are tuned to A4 = 415 Hz and were cleaned of noise by
their publishers.

## Stages

```sh
cargo run -p tune-harpsichord-stops --release -- fetch     # into the cache
cargo run -p tune-harpsichord-stops --release -- measure
cargo run -p tune-harpsichord-stops --release -- check     # chiff against the recordings
cargo run -p tune-harpsichord-stops --release -- emit --refit   # stops.tsv
cargo run -p tune-harpsichord-stops --release -- listen FOLDER   # WAV files
```

`stops.tsv` keeps what was fitted, for reading it without the recordings.

`listen` writes for each stop the same eight keys as recorded, as chiff
plays them, and one after the other; the first two are for
`chiff-tune compare`.

## Method

- Plucking point: a string plucked at the share β of its length has its
  n-th partial at sin(πnβ)/n. For each choir, the curve over the keyboard
  that misses the partials from 150 Hz to 6 kHz least, whatever the note's
  level, on levels taken 0.06 to 0.17 s after the attack; then the
  geometric mean over the instruments of a stop, so that none counts for
  more by having more notes.
- Pads: how much sooner a partial falls with them than without, the median
  by octave.
- Levels (`level`): the power of the first 0.3 s, the 4′ against the 8′
  (Flemish) by register and the front against the back 8′ (Barton).
- Two 8′ strings (`together`): how much stronger each partial of Barton's
  two together is than the powers of the two alone, 0.1 to 0.8 s after the
  attack; and by register their overtones together at the weakest moment
  (`together_least`).
- Treble (`above_2k`, `above_5k`): its share in the sound in the first
  0.1 s, to 0.4 s and to 0.8 s, nothing counting as weaker than -45 dB;
  each register the median of its notes, then the mean of the instruments
  of a stop. `by_key` is the mean over the three stretches, `by_time` the
  mean over the registers. The latter are held tight, so that chiff cannot
  grow dull unnoticed: without its treble boost, or with strings whose
  overtones die away twice as fast, `check` fails.
- chiff's own notes are measured in the same way. As every note of chiff is
  equally loud, a stop's level is read from a registration of it with the
  back 8′, as the gains of the two alone that make it up best.

The tolerances are in `inputs.toml`. They were set after chiff's sound, so
that `check` finds what changes from here on; a field that holds is not
proof of a perfect fit.

## Where chiff differs

- Single notes of the recordings differ from their neighbours by 5 dB and
  more above 2 kHz; chiff's do not.
- The pads damp the partials near 1.4 kHz less than measured over their
  first 15 dB: chiff's fall in two parts, set so that what is left above
  2 kHz after 0.4 s is as recorded. Recorded, the lowest key rings on as if
  its pad did not touch; chiff's does not.
- The 4′ is some 5 dB weaker below C5 than the Flemish one's.
- Two 8′ strings start in step and are 2 to 3 dB stronger together for
  the first 0.3 s than recorded, where the quills pluck a little apart.
  Below C3 their overtones then sink up to 3.6 dB under the recorded sum
  (0.5 dB recorded).
- The 4′ and the lute stop each rest on one instrument.
