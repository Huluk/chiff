# tune-upright

The upright piano's recipe: `PianoKind::Upright` tuned to recordings of three
uprights, softly to loudly, and compared with their releases.

Level: **the tables of partials are fitted, the body and the attack set by
hand.** `tables` rebuilds the tables of
`crates/chiff/src/instrument/piano/upright.rs` from the recordings. Those chiff
ships were fitted by scripts that did the same, and approved by ear; the
recipe never writes over them. It measures the recordings and chiff's upright
in the same way and compares the two.

## Data

| corpus | piano | keys, strengths | licence |
|---|---|---|---|
| `meta-piano` | Meta Piano (make not given) | 88, 4 | CC0 |
| `vcsl-upright` | Knight | 45, 2, with releases | CC0 |
| | Yamaha | 13, 3, with releases | CC0 |

The columns are those of the [grand's recipe](../piano/README.md#data), whose
measurements it shares.

- The Yamaha is recorded without its lowest partials (below some 120 Hz they
  lie 20 dB under the others'), left out of the fit below 170 Hz. Its releases
  are cut short and do not count.
- No recording has the pedal down.

Not used: the upright of BiVib (CC BY-NC-SA) and Helsinki 1967 (not to be
passed on), for their licences. FreePats' Upright Piano KW, a Kawai (CC0), has
its bass looped; it served as a check only.

## Stages

```sh
cargo run -p tune-upright --release -- fetch     # into the cache, 1.5 GB
cargo run -p tune-upright --release -- measure
cargo run -p tune-upright --release -- check     # chiff against the recordings
cargo run -p tune-upright --release -- tables    # fits chiff's tables
cargo run -p tune-upright --release -- emit --refit   # upright.tsv
```

`tables` starts from the grand's tables, renders chiff's notes with those found
so far, measures them as the recordings are and corrects the tables by what
they are off, in six rounds of some 5 s each. It keeps them as `tables.rs` in
the cache, for the hand to take over, and prints how they and the shipped ones
follow the recordings. On 2026-12-25:

| | levels off, median | falls off, median |
|---|---|---|
| shipped | 0.84 dB | 0.66 dB |
| fitted again | 0.82 dB | 0.61 dB |

| table | off the shipped one, median | nine in ten within |
|---|---|---|
| `LEVEL` (dB) | 0.33 | 1.66 |
| `FAST` (logarithm) | 0.07 | 1.08 |
| `SLOW` (logarithm) | 0.03 | 0.16 |
| `REST` (dB) | 0.75 | 4.27 |
| `STRONG` (dB) | 0.01 | 0.04 |
| `GENTLE` (dB) | 0.00 | 0.03 |

`FAST` and `REST` make up for each other, so they differ more than the falls
they give.

## Method

- Emphasis 0 is the Meta Piano's third strength of four, the Knight's louder
  and the Yamaha's middle one.
- Levels: what each partial 0.1 s after the strike lies above or below that of
  chiff's note on the same key, each piano counting alike, as a smooth table
  over keys and partials.
- Emphasis: how much more each partial rises than the note as a whole from the
  Meta Piano's second strength to its fourth and the Yamaha's second to its
  third, for a note 11 dB louder; and from the third to the first, the
  Knight's second to its first and the Yamaha's second to its first, for one
  13 dB softer, held at -24 dB. Partials that drown in the noise of the softer
  recording count as changed at least that much.
- Case (`body_` in the table of the fit): what sounds below the fundamental, by
  band and time, from C4 up.
  Recorded, it swells for 20 to 80 ms, the lower the longer, and falls by 1/e
  in some 0.16 s; its spectra are alike from key to key (they correlate by
  0.6 to 0.7); struck harder it keeps its place below the note or falls behind,
  and swells sooner. chiff's 72 resonances, one set for all keys, follow that.
- Attack (`attack_`): the level by band in the first 5, 15 and 40 ms. The uprights
  hardly start more abruptly when struck hard, so what the grand adds then
  (its hit, its overtones at once) is quieter or left out.
- Decay: each piano's median curve by region and partial, notes that have sunk
  into the noise counted as below it; the mean of their slopes over the pianos;
  two falling parts fitted to it.

## Where chiff differs

- The hammer's place, pedal, dampers and the noise of a release are
  the grand's: only the Knight has usable releases, and none has a pedal.
- The case's sound is more tonal than recorded, and it is only known from C4
  up, where the fundamental leaves room below it. Between 200 and 350 Hz it
  rings some 10 dB too loud from 0.1 s after the strike on.
- The first 5 ms above 1 kHz are some 7 to 19 dB quieter than recorded at an
  emphasis of 0.
- The Knight's treble knocks some 10 dB louder in the first 5 ms.
- Over the first 50 ms what sounds between the partials lies within 2 dB of
  the recordings up to 1 kHz, from G5 up to 500 Hz. Above that it is 8 to
  21 dB quieter: the knock ends at 600 Hz. How much of the recorded sound there
  is knock and how much the strings' abrupt start is open.
- Against the Kawai, which it was not fitted to, the levels of chiff's upright
  lie 2.8 dB off on average, those of its grand 3.0 dB; its decay from A4 up is
  nearer than the grand's.
