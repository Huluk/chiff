# tune-clarinet

The clarinet's recipe: chiff's bass and B♭ clarinet tuned to recordings:
their harmonics by note, how fast they speak and when their partials set
in.

Level: **measured and checked, set by hand.** The harmonics in
`crates/chiff/src/instrument/clarinet/mod.rs` of the bass clarinet above
G♯2 are this recipe's medians; those of the B♭ clarinet and of the bass
clarinet's lowest notes are Tontreffer's, which the recipe measures again
within 0.3 dB on average up to C6 (1 to 2 dB at F6 and A♯6, where it finds
a note Tontreffer's tracker lost). The attacks and delays are smooth curves
drawn through the medians.

## Data

`iowa-clarinet` (`tuning/data/iowa-clarinet.tsv`): University of Iowa
Musical Instrument Samples, free to use without restrictions: chromatic
scales, mf, one player on one day in an anechoic chamber (1998), so the
kinds differ by the instrument alone. The `singer` column holds the kind,
`note` the dynamic and the keys as they sound.

| kind | instrument | keys |
|---|---|---|
| `bass` | LeBlanc 7986 | C♯2–A♯5 |
| `b_flat` | Buffet R13 | D3–B6 |

The E♭ clarinet of the same recordings was fitted and left out on
2026-12-23: by ear its tone could not be told from the B♭ clarinet's (see
below).

Looked for and not found under a licence chiff can use: the clarinet in A,
alto clarinet, basset horn and contrabass clarinet. The Philharmonia's bass
clarinet could not be downloaded on 2026-12-23 (its archive answers 403).

## Stages

```sh
cargo run -p tune-clarinet --release -- fetch     # into the cache
cargo run -p tune-clarinet --release -- measure
cargo run -p tune-clarinet --release -- check     # chiff against the recordings
cargo run -p tune-clarinet --release -- emit --refit   # kinds.tsv
```

`kinds.tsv` keeps the recordings' medians, for reading them without the
recordings. The table of `measure` (`measured/clarinet/measured.tsv` in
the cache) has a line per note.

## Method

`chiff_tune::measure::held`, on the recordings and on chiff's own notes:

- harmonics: from 0.4 to 1 s after the onset, up to 7 kHz or the 24th;
  at each anchor the median of the notes within two semitones that found
  the partial, if at least half did, gaps filled from the neighbours;
- attack: from 10 to 90 % of the loudest 10 ms, the median within three
  semitones;
- delay: when a partial first reaches a tenth of its level, against the
  fundamental.

The breath is set by ear against `noise_db`: 14 dB above Tontreffer's on
the bass clarinet, 7 dB on the B♭ clarinet, still some 7 dB below the
recordings but for the B♭ clarinet's from B4 up. What lies between the
recorded harmonics is the player's: from 500 Hz up 20 to 35 dB above the
room's noise between the notes. It starts no stronger than it goes on, from
3 to 10 kHz over the first 0.1 s, nor does it in TinySOL.

## How far the kinds differ

At the same pitch, by permuting the labels of the notes in groups of six
semitones:

- bass against B♭: 9 dB per partial where chance gives 5 (p < 0.001);
  its attack 0.7 times as long (p = 0.02);
- E♭ against B♭: 4.0 dB where chance gives 3.5 (p = 0.14), at ff 4.6
  against 3.3 (p < 0.001); at both the same difference from G4 to C5. The
  attack does not differ (p = 0.4).

A note left out of the fit lies this far, in dB per partial, from its own
kind's curve and from the default blend:

| kind | keys | own | blend |
|---|---|---|---|
| bass | B2–G♯3 | 3.8 | 8.1 |
| bass | A3–G♯4 | 4.4 | 7.6 |
| bass | A4–A♯5 | 4.9 | 9.9 |
| E♭ | G3–F♯4 | 4.3 | 5.5 |
| E♭ | G4–C♯5 | 4.7 | 6.2 |
| E♭ | D5–B6 | 3.8 | 3.5 |
