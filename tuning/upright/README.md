# tune-upright

The upright piano's recipe: `PianoKind::Upright` tuned to recordings of three
uprights, softly to loudly, and compared with their releases.

Level: **fitted with throwaway scripts, a first fit.** The tables in
`crates/chiff/src/instrument/piano/upright.rs` start from the grand's and take
over how the uprights differ from it, corrected in five rounds by what chiff's
own notes measured. The recipe measures the recordings and chiff's upright in
the same way and compares the two. It writes nothing into chiff.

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
cargo run -p tune-upright --release -- emit --refit   # upright.tsv
```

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
- Case: what sounds below the fundamental, by band and time, from C4 up.
  Recorded, it swells for 20 to 80 ms, the lower the longer, and falls by 1/e
  in some 0.16 s; its spectra are alike from key to key (they correlate by
  0.6 to 0.7); struck harder it keeps its place below the note or falls behind,
  and swells sooner. chiff's 72 resonances, one set for all keys, follow that.
- Attack: the level by band in the first 5, 15, 40 and 100 ms. The uprights
  hardly start more abruptly when struck hard, so what the grand adds then
  (its hit, its overtones at once) is quieter or left out.
- Decay: each piano's median curve by region and partial, notes that have sunk
  into the noise counted as below it; the mean of their slopes over the pianos;
  two falling parts fitted to it.

## Where chiff differs

- The hammer's place, pedal, dampers and the noise of a release are
  the grand's.
- The case's sound is more tonal than recorded, and it is only known from C4
  up, where the fundamental leaves room below it.
- The Knight's treble knocks some 10 dB louder in the first 5 ms.
- Over the first 50 ms what sounds between the partials lies within 2 dB of
  the recordings up to 1 kHz, from G5 up to 500 Hz. Above that it is 8 to
  21 dB quieter: the knock ends at 600 Hz. How much of the recorded sound there
  is knock and how much the strings' abrupt start is open.
- Against the Kawai, which it was not fitted to, the levels of chiff's upright
  lie 2.8 dB off on average, those of its grand 3.0 dB; its decay from A4 up is
  nearer than the grand's.
