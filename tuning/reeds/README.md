# tune-reeds

The recipe of the organ's Krummhorn 8′. It says how loud the partials of its pipes are on
each key, how these start to speak, how much they flicker and how much noise is in them.
`emit --refit` writes `crates/chiff-organ/data/reeds.rs`. What chiff does with it:
[the organ](../../doc/dev/instruments/organ.md).

It measures the Trumpet and the Oboe too, to compare their tables with. Those came from
Tontreffer and are not written here.

## Data

| Corpus | What | Licence |
|---|---|---|
| `pitea-reeds` | [Piteå School of Music organ](https://familjenpalo.se/vpo/download/), sample set of 2025-07-27 by Lars Palo, Graham Goode and Panos Ghekas: the Cromorne 8′, the Trumpet 8′ and the Oboe 8′, each pipe | CC BY-SA 2.5 SE |
| `pitea` | the same organ's Principal 8′, which the reeds' levels are taken against | CC BY-SA 2.5 SE |

So the values go into `chiff-organ` alone. `fetch` gets the pipes listed, 55 MB of the reeds.
The files are named `.wav` but are WavPack.

## Stages

```sh
cargo run -p tune-reeds --release -- fetch
cargo run -p tune-reeds --release -- measure
cargo run -p tune-reeds --release -- check
cargo run -p tune-reeds --release -- emit --refit
cargo run -p tune-reeds --release -- report
cargo run -p tune-reeds --release -- listen <folder>
```

`listen` writes five keys, as recorded and as chiff plays them, for `chiff-tune compare`.

## Method

- **Partials**: the power of each in the spectrum from 0.6 to 1.8 s after the onset, both
  channels together, in dB against the whole tone. One that does not stand clear of the
  noise counts as -60 dB.
- **Character**: every key has a row of its own, half way between its pipe and the pipes
  around it, as the flue stops have.
- **Levels**: how loud each key is against the Principal's, as the makers of the sample set
  play the two, evened over the keys around it: the room is in both recordings. Their median is
  the rank's level in `ranks.tsv`.
- **Speech**: the levels of the partials 1, 2, 3 to 4, 5 to 8 and 9 to 24 over time: when each
  group reaches a tenth of its steady level, how long it takes from there to nine tenths, when
  it is loudest and by how much. The window's own rise is taken off. A row every three
  semitones, the median of the pipes up to three semitones off.
- **Between the harmonics**: how loud it sounds half way between two of them as the pipe
  starts, without what stays there, and how fast that falls.
- **Flicker**: how far the partials from the 9th move in level while the pipe is held, up to some
  20 Hz, without what the noise around them does.
- **Noise**: the noise between the harmonics from 2 kHz up, as a share of the whole there.

## How close it comes

chiff's notes measured as the recorded pipes are, every third key (`report`): the median
recorded / of chiff / of how far apart the two are on a key.

| | Krummhorn | Trumpet | Oboe |
|---|---|---|---|
| partials 1 to 8, dB | -15.0 / -15.6 / 1.3 | -11.8 / -10.1 / 2.7 | -16.6 / -14.5 / 2.0 |
| partials 9 to 24, dB | -38.2 / -39.2 / 1.7 | -40.0 / -40.2 / 2.9 | -46.1 / -45.9 / 2.2 |
| start of partials 2, 3–4, 5–8, 9 on, ms | 4.5 / 6.2 / 3.5 | 3.3 / 9.1 / 8.4 | 2.6 / 14.1 / 6.6 |
| rise, ms | 80.2 / 75.0 / 27.5 | 72.7 / 63.7 / 28.9 | 105.0 / 82.5 / 42.3 |
| peak, ms | 238.0 / 232.1 / 103.9 | 212.1 / 178.0 / 98.5 | 283.8 / 218.3 / 98.8 |
| swell, dB | 0.7 / 0.5 / 0.5 | 1.0 / 0.7 / 0.6 | 1.1 / 0.8 / 0.6 |
| settled, ms | 398.9 / 387.4 / 180.4 | 456.6 / 309.5 / 214.8 | 480.2 / 332.0 / 105.3 |
| between the harmonics, dB | -28.0 / -39.0 / 11.9 | -30.0 / -40.6 / 14.2 | -22.8 / -40.3 / 12.1 |
| its fall, ms | 96.1 / 84.1 / 28.0 | 94.1 / 84.1 / 16.0 | 98.1 / 98.1 / 32.0 |
| flicker, dB | 2.3 / 0.9 / 1.1 | 2.1 / 0.4 / 1.7 | 4.1 / 0.6 / 3.1 |

- The Trumpet's and the Oboe's tables were measured by other code. That their notes come out as
  close says that this measuring is sound.
- chiff's reeds start milder than recorded, on purpose: with half the swell, and 6 dB less between
  the harmonics. They flicker less too, two thirds of what their tables have
  ([why](../../crates/chiff-organ/README.md#the-reeds-as-modelled)).

## Not fitted here

- The Trumpet and the Oboe.
- How a reed wavers in level: ±2.5 %, all partials alike, chosen in the model.
- The recordings have the sound of their room, which also makes a pipe seem to start slower.
