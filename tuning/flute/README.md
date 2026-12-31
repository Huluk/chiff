# tune-flute

The flute's recipe: what [emphasis](../../doc/articulation.md#emphasis) changes on chiff's
bass, alto and concert flute. It also keeps the breath of the high notes, which is chosen by
ear.

Level: **fitted, exactly.** The tables and the attack in
`crates/chiff/src/instrument/flute/emphasis.rs` are this recipe's (`emphasis.tsv`). The
breath from D6 up (`breath` in `inputs.toml`) is by ear. The rest of the flute was fitted in
Tontreffer ([to what](../../doc/dev/instruments/flute.md#fitted-to)); of it the recipe only
compares the harmonics at mf with the recordings.

## Data

`iowa-flute` (`tuning/data/iowa-flute.tsv`): University of Iowa Musical Instrument
Samples, free to use without restrictions: chromatic scales, pp, mf and ff, one player in
an anechoic chamber (April 2000). The `singer` column holds the kind, `note` the
dynamic and the keys as they sound; the bass flute's pp has its A♯4 twice (`60-70,70-71`).

| kind | recorded | keys |
|---|---|---|
| `bass` | once | C3–B4 |
| `alto` | once | G3–B4 |
| `concert` | without vibrato, and with | B3–B6 |

No piccolo is among them. chiff's takes the concert flute's change from C6 up.

## Stages

```sh
cargo run -p tune-flute --release -- fetch     # into the cache
cargo run -p tune-flute --release -- measure
cargo run -p tune-flute --release -- check     # chiff against the recordings
cargo run -p tune-flute --release -- emit --refit   # emphasis.tsv
cargo run -p tune-flute --release -- report    # attack and breath by dynamic
```

## Method

`chiff_tune::measure::held` measures each note's harmonics from 0.4 to 1 s after its
onset, `chiff_tune::measure::emphasis` how they change:

- Each note at ff and pp is set against the mf of the same key and the same take, both
  against their fundamental, in bands around 250 Hz to 6.3 kHz. A partial that is lost in
  the noise counts as −60 dB; one 45 dB or more under the loudest at mf does not count, as
  chiff's breath covers it.
- At each anchor stands the median of the notes within three semitones, where at least half
  of them have a partial in the band, evened with the anchors beside it (1 : 2 : 1).
- From one band to the next the change never turns back. Bands out of order take their mean:
  on the flute the change is nearly the same at every Hz, and the largest value, which the
  [clarinet](../clarinet/README.md#emphasis) holds, would overstate it.
- The recordings stand at an emphasis of 0.8 and −0.8 (`emphasis_recorded` in
  `inputs.toml`), as on the clarinet; 1 and −1 go a quarter farther.
- From C6 up the concert flute's change is halved (`high_tone` in `inputs.toml`), by choice,
  not by the recordings.
- The attack from C6 up: how many times as long a note at ff and at pp takes to rise as the
  mf of its key and take, in the median (`attack.strong`, `attack.gentle`), as powers of
  the emphasis. chiff ramps it in from G5.

`check` compares the tables (`strong`, `gentle`), the attack, the breath as chosen, the
change read off chiff's own notes at ±0.8 (`heard`: within 2 dB at 0.8 and 4 dB at −0.8, the
lowest notes of the bass flute 7 dB), and the harmonics at an emphasis of 0 with the
recorded mf (`level_db`). Those of the concert flute lie within 2 dB by the median. Those of
the bass and the alto flute alone lie 4 and 6 dB off, up to 18: chiff has their harmonics at
two keys each, up to F♯3 and C4, and holds them above. The default blend plays the concert
flute there.

## What else changes

As the medians within three semitones, from `report`. chiff follows the rise from C6 up
([how](../../doc/dev/instruments/flute.md#emphasis)) and leaves the noise:

| concert flute | rise at pp, ms | mf | ff | noise against the tone at pp, dB | mf | ff |
|---|---|---|---|---|---|---|
| C4 | 223 | 211 | 233 | −33 | −33 | −34 |
| A4 | 367 | 216 | 170 | −38 | −38 | −38 |
| G5 | 254 | 206 | 110 | −38 | −33 | −30 |
| C6 | 252 | 102 | 44 | −38 | −35 | −30 |
| F6 | 275 | 77 | 26 | −36 | −31 | −33 |
| A♯6 | 305 | 188 | 36 | −35 | −33 | −33 |
