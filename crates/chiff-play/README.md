# chiff-play

Plays chiff's instruments from a MIDI keyboard connected to your computer.

```sh
cd crates/chiff-play
cargo run --release                    # a piano on the first keyboard found
cargo run --release -- harp            # another instrument
cargo run --release -- organ Launchkey # on the keyboard with this in its name
```

Enter stops it. The instruments: `piano`, `upright`, `harp`, `folk_harp`,
`harpsichord`, `guitar`, `classical`, `pizzicato`, `flute`, `clarinet`, `organ`, `plain`.

It is also an example of how to put [`chiff::Live`](../../doc/live.md) behind an audio
callback: [`src/main.rs`](src/main.rs).

- On Linux it needs ALSA's headers to build: `apt install libasound2-dev pkg-config`.
- It is not part of the workspace, as nothing else here needs a sound device: run cargo in
  this folder. It is not published.
- The organ's stops are [CC BY-SA 4.0](../chiff-organ/README.md), so a build of it that
  you pass on carries their credit.
