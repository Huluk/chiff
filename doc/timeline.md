# The timeline

## How to use

The last step of level 2: a piece's tracks, and any finished audio, on one
time axis, rendered while it plays and mixed block by block. Three types:

- `Part`: one thing that sounds. `Part::track(session, track)` is a
  performer's track, planned at once and rendered by the timeline.
  `Part::audio(samples, rate)` is finished audio, wherever it is from.
  `at` sets its start (µs, 0 by default), `gain_db` its gain, `pan` its
  place in [stereo](#stereo).
- `Timeline`: the piece, its parts at one sample rate.
- `Mixer`: a play head on it: `fill` writes the next samples into the
  caller's buffer, `seek` goes elsewhere.

```rust
let mut timeline = Timeline::new(48_000)?;
for track in &tracks {
    timeline.add(Part::track(&session, track)?)?;
}
let cajon = Part::audio(cajon, 48_000)?.gain_db(-3.0);
for start in hits {
    timeline.add(cajon.clone().at(start))?;
}

// on threads of the caller's
while timeline.render_next(from)? {}

// once timeline.ready(from) is far enough ahead
let mut mixer = timeline.mixer();
let count = mixer.fill(&mut block);
```

The rustdoc of `Timeline` holds a whole example, run by `cargo test`;
`crates/chiff/examples/piece.rs` renders a short piece and writes it as a
WAV:
`cargo run --release -p chiff --example piece -- OUT.wav [BPM [stereo]]`.

What comes out is mono f32 samples, or [stereo](#stereo) where asked for, full scale at ±1, at the timeline's
rate: for an audio output as they are, or for a file in a format of the
caller's. chiff reads and writes no files.

In C see [the C interface](c-interface.md#the-timeline), in Dart the
[package's README](../dart/README.md).

## Rendering while it plays

- `Timeline::render_next(from)` renders one sound: the one needed first
  when playing from sample `from` on. chiff starts no threads: call it in a
  loop on one of yours, or on several at once, with `from` where the
  playing is. It gives false once nothing from there on is left to begin.
- A sound that notes or tracks have in common is rendered once, and a
  release takes its level from its note instead of rendering it again.
- `Timeline::ready(from)` is the sample up to which a mixer starting at
  `from` can be read now. On one core of a laptop, 4 s of a piece are
  there within 0.3 s, of most within 0.1 s.
- `Mixer::fill` never waits. Where a sound is missing it stops short, with
  silence after, and goes on from there at the next call.
- `Timeline::sharing(&other)` starts a timeline that takes the sounds it
  has in common with `other` from there: for a track muted or at another
  gain, or other bars.

## How loud a piece is

Every note is at −16 LUFS over its loudest 400 ms, so a piece is louder
the more sounds at once. For pieces equally loud, set each to −16 LUFS
over its loudest 400 ms: give every part −16 less `Timeline::estimate` in
dB, or turn the whole by that much where it is played. There the limiter
lowers fewer than 1 % of pieces, by 0.2 dB at most; at −14 LUFS it lowers
15 %, by up to 2.2 dB. To give the parts of a timeline another gain, build
it again by `Timeline::sharing`.

| | From | Off by (dB) |
|---|---|---|
| `Timeline::estimate` | the notes of all tracks | −1.7 to 0.9; two tracks playing one line on one instrument −0.6 to 0.8 |
| the same of a single track | its notes | −0.3 to 1.7 for a line, −2.4 to 1.0 for chords and two hands |
| `Timeline::measure` | the piece, once rendered | 0; gives the peak too |

As found on 24 songs with every pitched instrument. The estimate takes
0.1 ms, and finished audio is measured for it. It adds the notes that sound
at one moment by power, but the same sound started twice at once by phase;
two instruments that play the same line may still be up to 5 dB off either
way. Do not add the estimates of several tracks: they need not be loudest at
the same moment.

## Parts

- A part is fixed in time. Another tempo is another track: the caller
  works out the events' times and builds the timeline anew. `at` moves a part, it does not stretch it.
- A track's part sounds past its last note by that note's release, and so
  does the timeline (`Timeline::samples`). To repeat a piece, or to go on
  with another, start the next part where the last note is let go
  (`Timeline::held`, or `Part::held` for one part), not where the sound is
  over. Both are samples and `at` takes µs: rounded up to a whole µs, the
  part starts on that very sample.
- Finished audio sounds whole and as loud as it is: chiff neither
  decodes, resamples nor levels it. A NaN or an infinity
  in it is refused (`InvalidAudio`).
- A clone of a part shares its samples. To mute a track or change its
  gain, build another timeline from the parts, or by `Timeline::sharing`
  from the tracks, and `seek` its mixer to the same sample; crossfade the two mixers to avoid a click.

## The mix

Each track is mixed apart by [its formula](planner.md#placements-and-the-mix),
its fade included, then added; each part is multiplied by its gain and added in
the order the parts were added, each sum rounded to f32.

Where the sum goes above 0.89 (−1 dBFS) it is held there by Tontreffer's
`LevelRule`. The sum is cut into cells of 1 ms; a cell over the limit
pulls the gain down to what it needs, over itself and the cell before,
reached over 5 cells and left over 200; where pulls overlap, the deepest
wins. Everywhere else the samples are the sum's, bit for bit.
`Timeline::unlimited` gives the plain sum, which may go above full scale.

## Stereo

Mono by default. `Timeline::stereo(Stereo::default())` puts a timeline in
stereo, and `Part::pan` a part from −1, wholly to the left, over 0, the middle,
to 1, wholly to the right:

```rust
let mut timeline = Timeline::new(48_000)?.stereo(Stereo::default())?;
timeline.add(Part::track(&session, &flute)?.pan(-0.4))?;
timeline.add(Part::track(&session, &guitar)?.pan(0.4))?;
```

- On the far side a part is quieter by `Stereo::level_db` and later by
  `Stereo::delay`, both times how far it is panned; in the middle both sides
  are alike. The defaults, 8 dB and 0.4 ms, are worked out for a pair of
  microphones as concerts are recorded with (ORTF: two cardioids 17 cm apart,
  110° between them) and a source at the edge of what it covers, 48° off the
  middle. There is no filter for the shadow of the head: over speakers the
  listener's own head makes it.
- **Added into one again**, by a phone or a single speaker, a part off the
  middle changes colour by its delay: one wholly to a side comes out 4 dB
  weaker around 1.25 kHz and its odd multiples and 3 dB stronger between them,
  by the defaults. A `delay` of 0 avoids that.
- `Mixer::fill` gives a left and a right sample in turns, and counts both.
  `Mixer::channels` is then 2. All else counts samples of one side:
  `samples`, `held`, `position`, `seek`, `ready`. The delay is in whole
  samples, and adds to `samples` at the end.
- A part has as much power as in mono, wherever it is, so `estimate` and
  `measure` give the same but where several parts play the same sound. Each
  side of a part in the middle is thus 3 dB below its mono samples: where a
  player gives mono to both speakers unchanged, stereo sounds 3 dB quieter.
- The peak limit holds both sides by one gain, so that nothing moves when it
  sets in.
- Finished audio is mono too, and panned as a track.

Sound from all around needs each part apart, for an engine that filters it by
its direction: a timeline for each part gives that now, but each holds its own
peaks ([roadmap](roadmap.md#later-versions)).

## The peak

`Timeline::peak` gives the largest absolute sample of the whole piece as a
mixer gives it, 0 for a timeline without samples. On an unlimited timeline
that is the peak of the plain sum, above 1 where the sum goes there; on a
limited one it is taken after the limit, so at most 0.89. It mixes the
piece once, in blocks, which takes as long as filling it, and allocates no
more than a mixer. Like a mixer it stops at a sound not rendered yet:
render all of it first. `Timeline::measure` gives the peak in dB with the
loudness, and nothing before all is rendered.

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
- `fill` gives how many samples were the piece's; past its end, and from
  a sound not rendered yet on, it writes silence. The end is where
  `position` is `samples`.
- A mixer is of the parts its timeline had when it was made; sounds
  rendered later are heard in it. Several
  may read the same samples on any threads at once.
- Cloning a mixer allocates, and dropping one frees its buffers and
  perhaps the samples it shares: do both off the audio thread.

## Not here

Sound from all around, live faders, a store of rendered sounds, effects and tempo are left to the
caller.
