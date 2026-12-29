# tune-swell

The recipe of the organ's swell box: how much quieter and duller an organ gets when its box is
closed. `emit --refit` writes `crates/chiff-organ/data/swell.rs`. What chiff does with it:
[the organ](../../doc/dev/instruments/organ.md#swell-box).

## Data

`palo-swell`: [three recordings](https://familjenpalo.se/vpo/swellbox-modeling/) by Lars Palo,
CC BY-SA 2.5 SE, so the values go into `chiff-organ` alone. In each a cluster is held on a
full swell while the box closes. `fetch` gets them.

| Organ | File |
|---|---|
| Bureå church | `BureaChurch1.wav` |
| Bureå funeral chapel | `BureaFuneral.wav` |
| Palo's house organ | `HemorgelKluster.wav` |

The page of the recordings names no licence itself. That all data of the site is CC BY-SA
Lars Hansen read there on 2026-12-29; 2.5 SE is the version its
[download page](https://familjenpalo.se/vpo/download/) states.

Looked for and not found on 2026-12-29: other free recordings of a swell box, on Zenodo and the
Internet Archive; on Freesound and Wikimedia Commons some searches failed.

## Stages

```sh
cargo run -p tune-swell --release -- fetch
cargo run -p tune-swell --release -- measure
cargo run -p tune-swell --release -- check
cargo run -p tune-swell --release -- emit --refit
cargo run -p tune-swell --release -- report
cargo run -p tune-swell --release -- listen <folder>
```

`listen` writes for each organ its closed part as recorded, and its open part through chiff's
box, for `chiff-tune compare --absolute`.

## Method

- The power in each octave from 125 Hz to 8 kHz, four times a second, averaged over the time
  the box stands open and over the time it is closed (`spans` in `inputs.toml`).
- The difference in dB, and of the three organs the median in each octave.
- A gain and a high shelf drawn through the seven medians by least squares.

## How close it comes

What a closed box takes, in dB (`report`):

| | 125 Hz | 250 Hz | 500 Hz | 1 kHz | 2 kHz | 4 kHz | 8 kHz |
|---|---|---|---|---|---|---|---|
| church | 8.4 | 10.1 | 14.2 | 16.1 | 13.9 | 11.3 | 14.5 |
| chapel | 6.1 | 6.6 | 7.0 | 11.4 | 6.9 | 11.6 | 5.3 |
| house | 6.1 | 7.1 | 14.4 | 17.6 | 13.0 | 14.3 | 10.9 |
| chiff | 5.8 | 7.8 | 11.9 | 12.8 | 12.9 | 12.9 | 12.9 |

- chiff is within 3.3 dB of the median everywhere. The most is at 1 kHz, where all three boxes
  take more than chiff's shelf can.
- The three organs differ from each other by up to 9 dB, so a closer curve would follow one of
  them, not swell boxes in general.
- The recordings hold their rooms too, and which part of a difference is the room's they do not
  tell.
