# The timeline

## How to use

The last step of level 2: a piece's plans, and any finished audio, on one
time axis, mixed block by block on demand. Three types:

- `Part`: one thing that sounds. `Part::plan(plan, samples)` is a
  performer's [`Plan`](planner.md) with its clips, rendered or loaded
  before and looked up by `samples`, by their ids say.
  `Part::audio(samples, rate)` is finished audio, wherever it is from.
  `at` sets its start (µs, 0 by default), `gain_db` its gain.
- `Timeline`: the piece, its parts at one sample rate.
- `Mixer`: a play head on it: `fill` writes the next samples into the
  caller's buffer, `seek` goes elsewhere.

```rust
let mut timeline = Timeline::new(48_000)?;
for plan in session.plan_all(&tracks)? {
    for clip in plan.clips() {
        if kept.get(clip.id()).is_none_or(|k| k.len() < clip.samples()) {
            let samples = renderer.render_clip(clip)?.samples;
            kept.insert(clip.id().clone(), samples.into());
        }
    }
    timeline.add(Part::plan(plan, |clip| kept.get(clip.id()).cloned())?)?;
}
let cajon = Part::audio(cajon, 48_000)?.gain_db(-3.0);
for start in hits {
    timeline.add(cajon.clone().at(start))?;
}

let mut mixer = timeline.mixer();
let count = mixer.fill(&mut block);
```

The rustdoc of `Timeline` holds a whole example, run by `cargo test`;
`crates/chiff/examples/piece.rs` plans a short piece and writes it as a
WAV:
`cargo run --release -p chiff --example piece -- OUT.wav [BPM]`.

What comes out is mono f32 samples, full scale at ±1, at the timeline's
rate: for an audio output as they are, or for a file in a format of the
caller's. chiff reads and writes no files.

In C see [the C interface](c-interface.md#the-timeline), in Dart the
[package's README](../dart/README.md).

## Parts

- A part is fixed in time. Another tempo is another plan: the caller
  works out the events' times and plans again, which renders nothing, and
  takes the clips it has by id. `at` moves a part, it does not stretch it.
- Finished audio sounds whole and as loud as it is: chiff neither
  decodes, resamples nor levels it. A NaN or an infinity
  in it is refused (`InvalidAudio`); in a plan's clips it is not looked
  for.
- A clone of a part shares its samples. To mute a track or change its
  gain, build another timeline from the parts and `seek` its mixer to the
  same sample; crossfade the two mixers to avoid a click.
- A clip may be given longer than planned (a longer render of its id,
  [longer renders](planner.md#longer-renders-of-an-id)), not shorter
  (`InvalidClip`): two plans may need one id at different lengths, so
  compare a kept clip's length with `Clip::samples`.

## The mix

Each plan is mixed apart by the formula of `Plan`, its track's fade
included, then added; each part is multiplied by its gain and added in
the order the parts were added, each sum rounded to f32.

Where the sum goes above 0.89 (−1 dBFS) it is held there by Tontreffer's
`LevelRule`. The sum is cut into cells of 1 ms; a cell over the limit
pulls the gain down to what it needs, over itself and the cell before,
reached over 5 cells and left over 200; where pulls overlap, the deepest
wins. Everywhere else the samples are the sum's, bit for bit.
`Timeline::unlimited` gives the plain sum, which may go above full scale.

## The peak

`Timeline::peak` gives the largest absolute sample of the whole piece as a
mixer gives it, 0 for a timeline without samples. On an unlimited timeline
that is the peak of the plain sum, above 1 where the sum goes there; on a
limited one it is taken after the limit, so at most 0.89. It mixes the
piece once, in blocks, which takes as long as filling it, and allocates no
more than a mixer.

chiff only measures. A target level, headroom, the most gain to give and
what counts towards the peak are the caller's: to bring a piece to full
scale, measure an unlimited timeline of what counts and give every part the
gain that follows.

## Mixers

- The same samples, bit for bit, in blocks of any size and from any
  start.
- `fill` and `seek` do not allocate, lock or fail: they may run in an
  audio callback. The first `fill` after a `seek` on a limited timeline
  also mixes the 0.2 s before it, which the gain depends on.
- `seek` counts in samples; `Timeline::sample_at` gives the sample a
  part at a time in µs starts on.
- `fill` gives how many samples were the piece's; past its end it writes
  silence.
- A mixer is of the parts its timeline had when it was made. Several
  may read the same samples on any threads at once.
- Cloning a mixer allocates, and dropping one frees its buffers and
  perhaps the samples it shares: do both off the audio thread.

## Not here

Stereo, live faders, a store of clips, effects and tempo are left to the
caller.
