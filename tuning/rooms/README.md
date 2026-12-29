# tune-rooms

The recipe of the rooms a timeline can sound in (`Timeline::room`): how long each takes to
die away, by octave, from recordings of a click in it. `emit --refit` writes
`crates/chiff/src/timeline/room/recorded.rs`. How chiff makes a room of these numbers:
[the room](../../doc/dev/room.md).

## Data

| Room | Manifest | Recordings | Licence |
|---|---|---|---|
| small | `empty-apartment` | an empty apartment, djericmark, one click in stereo | CC0 |
| hall | `kajahdus-konsa` | the concert hall of the Helsinki Conservatory, lehtoroni, two balloons in stereo | CC0 |
| church | `kalvtrask-church` | Kalvträsk church, a wooden church in Sweden, Lars Palo, two balloons in mono | public domain |

`fetch` gets the hall. The other two are downloaded by hand and adopted:

```sh
# small: https://freesound.org/s/731469/, with a login
# church: KalvtraskChurchIR.rar on https://familjenpalo.se/vpo/ir-recordings/, unpacked
cargo run -p chiff-tune -- data adopt empty-apartment <folder>
cargo run -p chiff-tune -- data adopt kalvtrask-church <folder>
```

Left out: Kajahdus's third recording of the hall, whose decays are those of the first within
0.08 s, so probably the same balloon.

## Stages

```sh
cargo run -p tune-rooms --release -- measure
cargo run -p tune-rooms --release -- check
cargo run -p tune-rooms --release -- emit --refit
cargo run -p tune-rooms --release -- listen <folder> [WAV ...]
```

`listen` writes a recorded click and chiff's for each room, and each dry WAV given in all
rooms, equally loud.

## Method

- In each octave from 125 Hz to 8 kHz (Butterworth, third order, forwards and backwards) the
  energy still to come is summed from the end (Schroeder 1965), the power of the last tenth
  taken off as noise. A line through its fall from −5 to −25 dB, made up to 60 dB, is the
  decay.
- The median over a room's recordings and channels, to 0.01 s.
- **How loud the room is** the recordings do not tell: nobody knows how loud the clicks were
  by themselves. It is one number for each room, chosen by ear (`level_db` in
  `inputs.toml`). It is spread over the octaves as if as much came back at each moment in all
  of them, so that an octave that lasts twice as long holds 3 dB more.

## How close it comes

`check` measures what chiff gives back of a click as the recordings are measured (`rings`):
within 3 % at 1 kHz and 2 kHz but for 4 % in the hall, within 12 % in every octave, the
worst at 8 kHz in the church and the hall (0.14 and 0.08 s too long).

The first 50 ms are not a real room's: chiff has no single echoes.

Side by side (`listen`, then `chiff-tune compare`) chiff's click is brighter than a balloon,
by 10 to 20 dB from 5 kHz up in the church: a balloon is dull by itself, chiff's click is
not, and which part of that is the room's cannot be told from these recordings.
