# tune-harpsichord-stops

The recipe of the harpsichord's stops: where the quills of each pluck the
strings, and how much sooner the pads of the lute stop let each partial
die away.

Level: **measured and checked, set by hand.** The constants in
`crates/chiff/src/instrument/harpsichord/` (`stops.rs`, and `PADS`,
`PADS_ACROSS` and `BRILLIANT` in `mod.rs`) were read off these recordings
and rounded; this recipe measures the plucking points and the pads again
and compares them with chiff's. It writes nothing into chiff.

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
```

`stops.tsv` keeps what was fitted, for reading it without the recordings.

## Method

- Plucking point: a string plucked at the share β of its length has its
  n-th partial at sin(πnβ)/n. For each choir, the curve over the keyboard
  that misses the partials from 150 Hz to 6 kHz least, whatever the note's
  level, on levels taken 0.06 to 0.17 s after the attack; then the
  geometric mean over the instruments of a stop, so that none counts for
  more by having more notes.
- Pads: how much sooner a partial falls with them than without, the median
  by octave.
- chiff's own notes are measured in the same way.

Set by comparing the sound by hand, not repeated here:

- the levels of the stops. The 4′ of the Flemish one lies 1 dB below its 8′
  in the bass, 3 to 5 dB in the middle and 9 dB in the treble; Barton's
  front choir lies about 2.5 dB below its back one;
- two 8′ strings together: Barton's with both drawn has each partial as
  strong as the two add up to in power (±3 to 4 dB), at every time looked
  at;
- brightness: the centroid and the share of the sound above 2 and 5 kHz, in
  the first 0.1 s, to 0.4 s and to 0.8 s, by register, against each choir
  recorded. chiff's lie among the instruments', its 4′ up to 3 dB above the
  one there is.

## Where chiff differs

- Single notes of the recordings differ from their neighbours by 5 dB and
  more above 2 kHz; chiff's do not.
- The pads damp the partials near 1.4 kHz less than measured over their
  first 15 dB: chiff's fall in two parts, set so that what is left above
  2 kHz after 0.4 s is as recorded. Recorded, the lowest key rings on as if
  its pad did not touch; chiff's does not.
- The 4′ and the lute stop each rest on one instrument.
