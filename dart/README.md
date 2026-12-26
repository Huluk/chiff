# chiff for Dart

Dart bindings to chiff's [C interface](../doc/c-interface.md). Not
published; used by a git dependency on this folder, pinned to a commit.

```dart
import 'package:chiff/chiff.dart';

final sound = render(
  '{"note": {"instrument": {"flute": {}}, "hz": 440.0, "length": 500000}}',
  48000,
);
```

- `render(request, sampleRate, organ: false)`: a `Rendered`, its
  `samples` a `Float32List` of their own and `held` the sample where the
  sound is let go, its release following
  ([a note's length](../doc/concepts.md#a-notes-length)); a refused request throws a
  `ChiffException` with chiff's code (`ChiffError`) and message.
  `organ: true` passes the organ's data, which an organ needs.

Each call blocks the isolate it runs in until the sound is rendered; run
long sounds in an isolate of their own (`Isolate.run`).

- `ChiffSession(session, organ: false)`: a planning session from its
  JSON map (`doc/c-interface.md`, "Sessions and plans");
  `plan(track)` and `planAll(tracks)` give `Plans`: per track its
  clips (id, samples, keep), placements, fade and where its last note
  is let go (`held`), read from chiff's
  JSON. A refused track throws a `ChiffException` with its `track` and
  `event` where known.
- `Plans.render(track, clip)`: a clip's samples, rendered in an isolate
  of its own; `dispose()` frees the plans once no render runs.
- `Plans.renderAudio(track, clip)`: the same samples as a `ChiffAudio`
  for a `ChiffTimeline`, never copied into Dart.
- `mixSpan(plan, clips, from, out)`: adds a track's placements into
  `out` from sample `from` on by the mix formula of chiff's `Plan`,
  bit for bit; `dart/test/plan_test.dart` checks it against
  `crates/chiff/fixtures/mix.txt` and a piece's Rust mix.
- `ChiffTimeline(sampleRate, unlimited: false)`: a piece
  ([the timeline](../doc/timeline.md)): `addTrack(session, track, rubato:)`,
  `addPlan(plans, track, clips)` and `addAudio(audio)`, each `at` a
  `Duration` with a `gainDb`. Clips are `ChiffAudio`s of
  `Plans.renderAudio`, other audio `ChiffAudio(samples, sampleRate)`,
  copied once; both are shared.
- `ChiffTimeline.render(from: 0, workers: 2)` renders its tracks in other
  isolates, what is needed first from sample `from` on; call it again to
  go on from elsewhere. `ready(ahead)` completes once so much can be
  read. `renderSync()` renders all in this isolate instead, for tests.
  `ChiffTimeline.sharing(other)` takes the sounds `other` has.
- `ChiffRubato(track, strength: 0.5, slowEnding: true, melodyLead:)`: the
  timing a player adds, from the track with the melody
  ([rubato](../doc/planner.md#rubato)); give it to every track that shares
  its beat. `at(time)` is when something written at `time` is played. How
  loud and how strongly notes are played is the track's `expression`.
- `scoreLeftHand(track, leftHand)`: the notes of a left hand written under the
  melody of a track, as event maps to add to one
  ([the score](../doc/c-interface.md#the-score)); `leftHand` holds the `bars`
  and what is known of the `figure`, the `key` and the `chords`.
- `scoreRightHand(track, rightHand)`: likewise notes under the melody for the
  hand that plays it, on the piano, so that it sounds fuller; `rightHand` holds
  the `bars`, the `amount` and what is known of the `key` and the `chords`.
  Add them to the track before `scoreLeftHand`.
- `ChiffTimeline.estimate()`: about how loud a piece is before it is
  rendered, `TrackPlan.loudness` for one track of a plan;
  `ChiffTimeline.measure()` tells it exactly once rendered
  ([how loud a piece is](../doc/timeline.md#how-loud-a-piece-is)).
- `ChiffTimeline.mixer()`: a `ChiffMixer`: `fill(out)` writes the next
  samples into a `Float32List`, `seek(sample)` goes elsewhere
  (`ChiffTimeline.sampleAt` for a `Duration`). It does not run in an
  isolate of its own: fill in blocks.
- `ChiffTimeline.peak()`: the largest absolute sample of the whole piece,
  above 1 where an unlimited timeline goes there, measured in an isolate
  of its own. Until it ends nothing can be added; `dispose()` then frees
  the timeline after it.
- Free each of the three by `dispose()`, in any order.

## Building

The build hook compiles `crates/chiff-c` (with the organ) from this
repository's sources with cargo, for the target the app is built for, and
bundles it as a dynamic library. It needs `rustup` and `cargo` on the
`PATH`; rustup installs the toolchain `rust-toolchain.toml` pins and
the hook adds the target's standard library where it is missing. Android
builds link with the NDK the hook is given. The first build takes a few
seconds to a minute; later ones only rebuild after a change.

Known limit: the first build may need network, for whichever of these
is missing locally: the pinned toolchain (`rust-toolchain.toml`), the
target (the hook runs `rustup target add`), and cargo's download of
chiff-c's crates (serde, serde_json). With all present it builds
offline.

## Licences

Every build of the package embeds the chiff-organ data (CC BY-SA 4.0,
see [chiff-organ](../crates/chiff-organ/README.md)), whether or not
`organ: true` is passed: every app that ships the package must carry
the credit (CC BY-SA 4.0), which `LICENSE` holds and Flutter shows on its
licence page.

`LICENSE` holds the licences of every crate built into the library
(chiff's MIT, chiff-organ's CC BY-SA 4.0, and the MIT texts of
serde and the others) and the credits of the values fitted to
recordings (`CREDITS.md` of the workspace, chiff-score and chiff-organ) in the
format Flutter shows on an app's licence page. It also names the crates
that only run while the library is built (serde's derive macro and its
dependencies), whose notices copies need not carry. `dart tool/licenses.dart`
writes it; a test checks it is current, so it fails when `cargo tree`'s list
of crates changes.
