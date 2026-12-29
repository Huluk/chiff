# tune-clarinet

The clarinet's recipe: chiff's bass and B♭ clarinet tuned to recordings:
their harmonics by note, how fast they speak, when their partials set in and
what [emphasis](#emphasis) changes.

Level: **measured and checked, set by hand.** The harmonics in
`crates/chiff/src/instrument/clarinet/mod.rs` of the bass clarinet above
G♯2 are this recipe's medians; those of the B♭ clarinet and of the bass
clarinet's lowest notes are Tontreffer's, which the recipe measures again
within 0.3 dB on average up to C6 (1 to 2 dB at F6 and A♯6, where it finds
a note Tontreffer's tracker lost). The attacks and delays are smooth curves
drawn through the medians. The tables of the emphasis (`emphasis.rs` there) are
this recipe's fit, exactly.

## Data

`iowa-clarinet` (`tuning/data/iowa-clarinet.tsv`): University of Iowa
Musical Instrument Samples, free to use without restrictions: chromatic
scales, pp, mf and ff, one player on one day in an anechoic chamber (1998), so the
kinds differ by the instrument alone. The `singer` column holds the kind,
`note` the dynamic and the keys as they sound; the bass clarinet's pp has its E3
twice (`49-52,52-59`). All but the emphasis is fitted to the mf.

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

`kinds.tsv` keeps the recordings' medians and the tables of the emphasis, for reading them without the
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

The breath is set by ear against `noise_db` (`fixed` in `inputs.toml`, which
`check` compares with; `kinds.tsv` keeps the recorded one): 14 dB above Tontreffer's on
the bass clarinet, 7 dB on the B♭ clarinet, still some 7 dB below the
recordings but for the B♭ clarinet's from B4 up. What lies between the
recorded harmonics is the player's: from 500 Hz up 20 to 35 dB above the
room's noise between the notes. It starts no stronger than it goes on, from
3 to 10 kHz over the first 0.1 s, nor does it in TinySOL. The bass clarinet's
is 7 dB louder than the B♭ clarinet's; recorded, by 6 to 14 dB.

Not measured here: the attacks of tongued notes, fitted to TinySOL (CC BY 4.0), the
ChoraleBricks chorales (CC BY 4.0), the URMP dataset (CC0) and VSCO 2 Community
Edition (CC0), and the crossfades of slurs, fitted to the ChoraleBricks chorales and
URMP. No slurs of a bass clarinet were recorded; it has the B♭ clarinet's.

## Emphasis

`src/emphasis.rs`: what an emphasis adds to the partials is how they change from mf to
ff, below 0 from mf to pp. The recordings stand at 0.8 and −0.8, by ear
(`emphasis_recorded` in `inputs.toml`); 1 and −1 go a quarter farther.

- Each key's note is set against the mf of the same key, both levels against their
  fundamental, in bands around 250 Hz to 6.3 kHz. Loud partials count for more, as a band is
  a sum of power. A partial that is lost in the noise at pp counts as −60 dB.
- At each anchor stands the median of the notes within three semitones, evened with the
  anchors beside it (1 : 2 : 1), so that neighbouring notes stay alike.
- From one band to the next the change never turns back: the highest partials are lost in
  the noise on both sides, where they seem not to change.
- `check` compares the tables (`strong`, `gentle`) and also reads the change off chiff's own
  notes at ±0.8 as off the recordings (`heard`): within 4 dB at 0.8 and 9 dB at −0.8.

What else changes in the recordings and is not in chiff, as the median over the keys and the
middle half of them:

| | bass, pp | bass, ff | B♭, pp | B♭, ff |
|---|---|---|---|---|
| rise, times the mf's | 1.9 (1.5–3.0) | 1.1 (0.8–2.3) | 2.4 (1.2–3.9) | 1.2 (0.8–2.6) |
| noise against the tone, dB | −2 (−5 to 1) | −1 (−4 to 1) | 4 (1 to 8) | 1 (−1 to 2) |

A pp note rises about twice as slowly. chiff leaves the attack to the onset
([why](../../doc/dev/instruments/clarinet.md#emphasis)). At ff partials appear that the mf
does not have above the noise; chiff has none there either.

## How far the kinds differ

```sh
cargo run -p chiff-tune --release -- data fetch iowa-clarinet
cargo run -p chiff-tune --release -- data fetch iowa-clarinet-kinds
cargo run -p tune-clarinet --release -- kinds
```

`iowa-clarinet-kinds` lists the E♭ clarinet at mf and ff, from the same
recordings; the B♭ clarinet at ff is in `iowa-clarinet`. The E♭ clarinet's are compared here only; no
value in chiff is fitted to them. The comparison is in `src/kinds.rs` and
comes out the same each time.

At the same pitch, against the labels of the notes permuted 9999 times
within groups of six semitones:

| kinds | dynamic | dB per partial | by chance | p | attack | p |
|---|---|---|---|---|---|---|
| bass against B♭ | mf | 5.5 | 2.6 | 0.0001 | × 0.74 | 0.008 |
| E♭ against B♭ | mf | 2.3 | 2.2 | 0.24 | × 1.41 | 0.015 |
| E♭ against B♭ | ff | 3.3 | 2.5 | 0.003 | × 0.89 | 0.51 |

The levels are means over each group, down to -45 dB. The bass clarinet
stands apart. The E♭ clarinet's harmonics do not at mf, and a little at ff;
its attack is longer at mf but not at ff.

A note left out lies this far, in dB per partial, from the median of the
other notes of its kind within two semitones and from chiff's default blend
at its key (mf):

| kind | keys | own | blend |
|---|---|---|---|
| bass | B2–G♯3 | 4.0 | 7.2 |
| bass | A3–G♯4 | 3.8 | 7.0 |
| bass | A4–A♯5 | 4.5 | 8.7 |
| E♭ | G3–F♯4 | 4.1 | 5.0 |
| E♭ | G4–C♯5 | 3.2 | 5.4 |
| E♭ | D5–B6 | 3.8 | 4.2 |

These replace figures of 2026-12-23 whose script was not kept. They differ
in size, as the method was written anew. What they say of the harmonics is
broadly the same; the E♭ clarinet's attack was then found not to differ (p
= 0.4).
