# The timeline

Put a piece's [tracks](tracks.md), and any finished audio, on one time axis. The timeline
renders them while the piece plays and mixes them block by block.

```rust
let mut timeline = Timeline::new(48_000)?;
for track in &tracks {
    timeline.add(Part::track(&session, track)?)?;
}
let cajon = Part::audio(cajon, 48_000)?.gain_db(-3.0);
for start in hits {
    timeline.add(cajon.clone().at(start))?;
}

// On a thread of yours, or several:
while timeline.render_next(from)? {}

// Once timeline.ready(from) is far enough ahead, in the audio callback:
let mut mixer = timeline.mixer();
let count = mixer.fill(&mut block);
```

- `Part`: one thing that sounds, a track or finished audio.
- `Timeline`: the parts of a piece, at one sample rate.
- `Mixer`: a play head. `fill` writes the next samples, `seek` goes elsewhere.

You get f32 samples at the timeline's rate, full scale at ±1, mono or in
[stereo](#stereo), dry or in a [room](#a-room). chiff reads and writes no files.

The rustdoc of `Timeline` has a whole example. To hear one, run
`cargo run --release -p chiff --example piece -- OUT.wav [BPM [stereo] [small|hall|church]]`.
The timeline is also in [C](c-interface.md#the-timeline), [Dart](../dart/README.md) and
[JavaScript](../js/README.md).

## Parts

| Option | Sets | Default |
|---|---|---|
| `at` | when the part starts, in µs | 0 |
| `gain_db` | its gain, at most 48 dB | 0 |
| `pan` | its place in [stereo](#stereo), −1 to 1 | 0 |

- **Audio** sounds as it is. Decode it and bring it to the timeline's rate yourself. A
  NaN or an infinity in it is refused.
- **Another tempo** means another track: work out the new times and build the timeline
  again. `at` moves a part, it does not stretch it.
- **To repeat a piece**, or to follow it with another, start the next part at
  `Timeline::held`, where the last note is let go. `Timeline::samples` is later, as it
  includes the last release. `held` is in samples and `at` in µs: round up to a whole µs
  and the part starts on that very sample.
- **To mute a track or change its gain**, build another timeline with
  `Timeline::sharing(&old)`. It takes over the sounds already rendered. `seek` its mixer
  to the same sample and crossfade the two.
- A clone of a part shares its samples.

## Rendering while it plays

- `render_next(from)` renders one sound, the one needed first when playing from sample
  `from` on. It gives false once there is nothing left to begin.
- chiff starts no threads. Call it in a loop on one of yours, or on several at once.
- `ready(from)` is the sample up to which a mixer starting at `from` can play now. On one
  core of a laptop, the first 4 s of a piece are ready within 0.3 s.
- A sound that several notes share is rendered once.

## Mixers

- `fill` never waits. If a sound is not rendered yet, it stops there, writes silence for
  the rest and goes on from there at the next call. It returns how many samples were the
  piece's. The piece is over where `position` is `samples`.
- `fill` and `seek` do not allocate, lock or fail, so you may call them in an audio
  callback. Clone and drop mixers elsewhere.
- `seek` counts in samples. `Timeline::sample_at` turns a time into one.
- The samples are the same, bit for bit, whatever the block size and the start.
- A mixer plays the parts its timeline had when it was made, and hears sounds rendered
  later. Several mixers may run at once.

## The mix

Parts are multiplied by their gain and added. Where the sum would go above 0.89
(−1 dBFS), the gain dips for a moment to hold the peak there. `Timeline::unlimited`
leaves the peaks as they are, also above full scale.

## How loud a piece is

Each note is at −16 LUFS, so a piece is louder the more notes sound at once. To make
pieces equally loud, bring each to −16 LUFS over its loudest 400 ms:

1. Take `Timeline::estimate`, in LUFS.
2. Turn the piece by −16 minus that, in dB, where it is played, or give every part that
   gain in a new timeline.

| | When | Accuracy |
|---|---|---|
| `Timeline::estimate` | at once, from the notes | usually within 2 dB |
| `Timeline::measure` | once all is rendered | exact; gives the peak too |

- At −16 LUFS the peak limit hardly ever sets in. At −14 LUFS it does in about one piece in
  seven, by up to 2.2 dB.
- Two instruments that play the same line can put the estimate up to 5 dB off.
- Do not add the estimates of single tracks. They need not be loudest at the same moment.

### The peak

`Timeline::peak` gives the largest absolute sample of the whole piece: at most 0.89, or
the plain sum's on an unlimited timeline. Render everything first, as it stops at a sound
that is missing. It mixes the whole piece once.

To bring a piece to full scale, measure an unlimited timeline and give every part the gain
that follows.

## Stereo

A timeline is mono by default. Put it in stereo and pan its parts, from −1, left, to 1,
right:

```rust
let mut timeline = Timeline::new(48_000)?.stereo(Stereo::default())?;
timeline.add(Part::track(&session, &flute)?.pan(-0.4))?;
timeline.add(Part::track(&session, &guitar)?.pan(0.4))?;
```

On the far side a part is quieter and a little later, as between two microphones:

| `Stereo` | For a part wholly to one side | Range | Default |
|---|---|---|---|
| `level_db` | how much quieter the far side is | 0 to 48 dB | 8 dB |
| `delay` | how much later | 0 to 10 ms | 0.4 ms |

- `fill` writes a left and a right sample in turns and counts both; `Mixer::channels` is
  2. Everything else counts samples of one side.
- If both sides may be added into one again, as by a phone's speaker, set `delay` to 0.
  Otherwise parts off the middle change colour.
- A part is as loud as in mono, wherever it is, so `estimate` and `measure` still hold.
  Each side of a part in the middle is 3 dB below its mono samples.
- Audio parts are mono too, and panned alike.

## A room

A timeline is dry by default: you hear the instruments and nothing around them. Put it in a
room and it rings:

```rust
let church = Room::new(RoomKind::Church).amount(0.5);
let timeline = timeline.room(church)?;
let dry = timeline.clone().room(None)?;
```

| `RoomKind` | Is | Rings for about |
|---|---|---|
| `Small` | a small room without furniture | 1.2 s |
| `Hall` | a concert hall | 1.8 s |
| `Church` | a wooden church | 2.4 s |

`amount`, 0 to 1, is how much of the room you hear. At 1, the default, it is as from a seat
in it; at 0 you hear none of it. Less sounds nearer: 0.5 makes the room 6 dB quieter.

- The room rings on after the last sound. `Timeline::samples` counts that in,
  `Timeline::held` does not.
- In stereo the room is wide, wherever the parts are panned. In mono it is a room too, only
  narrower.
- A piece stays about as loud: three pieces tried changed by less than 1 dB. `measure`
  counts the room in, `estimate` leaves it out.
- `room` takes some 10 ms. So does the first `fill` after a `seek` on a slow device, as it
  mixes what still rings from before. Otherwise a room costs little.
- To switch rooms while a piece plays, build the other timeline with `Timeline::sharing`,
  put it in the other room, `seek` its mixer to the same sample and crossfade.

## Not here

Surround sound, live faders, other effects, tempo changes and a store of rendered sounds are up
to you. For sound from all around, make one timeline for each part and let your engine
place it.
