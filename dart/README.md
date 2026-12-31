# chiff for Dart

chiff in Dart: natively through its [C interface](../doc/c-interface.md), on
the web through its [WebAssembly module](../js/README.md), by one API. Not
published; used by a git dependency on this folder, pinned to a commit.

```dart
import 'package:chiff/chiff.dart';

await loadChiff(); // for the web; does nothing natively
final sound = render(
  '{"note": {"instrument": {"flute": {}}, "hz": 440.0, "length": 500000}}',
  48000,
);
```

- `loadChiff(module:)`: loads the module [on the web](#on-the-web).
- `render(request, sampleRate, organ: false)`: a `Rendered`, its
  `samples` a `Float32List` of their own and `held` the sample where the
  sound is let go, its release following
  ([a note's length](../doc/concepts.md#a-notes-length)), in a track `leadIn` the sample its
  time starts at; a refused request throws a
  `ChiffException` with chiff's code (`ChiffError`) and message.
  `organ: true` passes the organ's data, which an organ needs.

Each call blocks the isolate it runs in until the sound is rendered; run
long sounds in an isolate of their own (`Isolate.run`).

- `ChiffSession(session, organ: false)`: the sample rate, A4 and tuning of
  tracks, from its [JSON map](../doc/dev/json.md#sessions-and-tracks). `render(track)`
  gives a single track as a `Rendered`, all of it at once.
- `ChiffTimeline(sampleRate, unlimited: false, stereo:, room:)`: a piece
  ([the timeline](../doc/timeline.md)): `addTrack(session, track, rubato:)`
  and `addAudio(audio)`, each `at` a `Duration` with a `gainDb`,
  and in [stereo](../doc/timeline.md#stereo) (`ChiffStereo()`) with a `pan`. `setRoom(ChiffRoom(ChiffRoomKind.church, amount: 0.5))` puts it in
  a [room](../doc/timeline.md#a-room), null takes it out again. A refused
  track throws a `ChiffException` with its `event` where known. Audio is a
  `ChiffAudio(samples, sampleRate)`, copied once and shared.
- `ChiffTimeline.render(from: 0, workers: 2)` renders its tracks in other
  isolates, what is needed first from sample `from` on; call it again to
  go on from elsewhere. `ready(ahead)` completes once so much can be
  read. `renderSync()` renders all in this isolate instead, for tests.
  `ChiffTimeline.sharing(other)` takes the sounds `other` has.
- `ChiffRubato(track, strength: 0.5, slowEnding: true, melodyLead:)`: the
  timing a player adds, from the track with the melody
  ([rubato](../doc/arranging.md#rubato)); give it to every track that shares
  its beat. `at(time)` is when something written at `time` is played. How
  loud and how strongly notes are played is the track's `expression`, how
  unevenly notes are struck its `unevenness`.
- `arrangeLeftHand(track, leftHand)`: the notes of a left hand written under the
  melody of a track, as event maps to add to one ([the
  arrangement](../doc/c-interface.md#the-arrangement)); `leftHand` holds the
  `bars`, the `key` and what is known of the `figure` and the `chords`.
- `arrangeRightHand(track, rightHand)`: likewise notes under the melody for the
  hand that plays it, so that it sounds fuller; `rightHand` holds the `bars`, the
  `key` and what is known of the `figure`, the `chords` and, for a piano, the
  `amount`.
  Add them to the track before `arrangeLeftHand`.
- `arrangeFingerstyle(track, fingerstyle)`: likewise the bass and broken chords with
  which a [guitar](../doc/arranging.md#fingerstyle-guitar) accompanies its own tune;
  `fingerstyle` holds the `bars`, the `key` and, if known, the `chords`.
- `findOrnaments(track)`: the ornaments a track is played with, each with the
  place of its event, in the names its `ornaments` take under `given`: to show
  them, or to choose them over a whole song and play it in parts
  ([the arrangement](../doc/dev/json.md#ornaments-chosen)).
- `findChords(tune)`: chords to accompany a tune, each with its tick
  ([chords for a tune](../doc/dev/json.md#chords-for-a-tune)); `tune` holds
  its `key`, its `notes` and its `metre`. `findDownbeat(tune)`: the tick of its
  first bar line, if there is an upbeat to find. `findKey(tune)`: its key, guessed,
  by its key `signature` if given.
- `findVoicings(chords)`: the MIDI keys to play each of a row of chords on, near the
  one before ([voicings](../doc/dev/json.md#voicings)).
- `arrangeStrums(tune, strumming)`: a guitar's strums for a tune, by the `chords` in
  `strumming` and in its `style`, in ticks ([strums for a tune](../doc/dev/json.md#strums-for-a-tune)).
  `findGrip(chord, tuning:)`: the keys a guitar plays one chord with.
- `readMidi(bytes, instruments:)`: a MIDI file's `bars`, `metres` and `parts`,
  each with a `track` to change and to give to `addTrack`
  ([MIDI files](../doc/dev/json.md#midi-files)). It is null where chiff has
  not the instrument the file names; `instruments` chooses one for each part.
- `ChiffTimeline.estimate()`: about how loud a piece is before it is
  rendered;
  `ChiffTimeline.measure()` tells it exactly once rendered
  ([how loud a piece is](../doc/timeline.md#how-loud-a-piece-is)).
- `ChiffTimeline.mixer()`: a `ChiffMixer`: `fill(out)` writes the next
  samples into a `Float32List`, `seek(sample)` goes elsewhere
  (`ChiffTimeline.sampleAt` for a `Duration`). It does not run in an
  isolate of its own: fill in blocks.
- `ChiffTimeline.leadIn`: the sample [0:00 falls on](../doc/timeline.md#where-000-is). Start
  a click or a picture that goes along this many samples after the mixer.
- `ChiffTimeline.peak()`: the largest absolute sample of the whole piece,
  above 1 where an unlimited timeline goes there, measured in an isolate
  of its own. Until it ends nothing can be added; `dispose()` then frees
  the timeline after it.
- Free each of the three by `dispose()`, in any order.

## On the web

The API is the same, compiled by dart2js or dart2wasm, but for these:

- **Load it first.** `await loadChiff(module: url)`, where `url` is that of
  the module's `chiff.js`, by default `chiff/chiff.js` beside the page. Until
  it completes, all else throws a `StateError`. It throws a
  `ChiffLoadException` where it finds no module, and may be called again.
- **Build and serve the module yourself**: `js/wasm` is not in git. In a clone
  of this repository at the commit the app pins:

  ```sh
  js/build.sh organ    # says what it needs
  mkdir -p APP/web/chiff
  cp js/wasm/chiff.js js/wasm/chiff_bg.wasm APP/web/chiff/
  ```

  Both files stay side by side, and are built anew when the pin moves. With
  the organ the module is 1.5 MB, 0.4 MB compressed with Brotli; for its
  browsers see [there](../js/README.md#building).
- **The organ** needs `organ: true`, as natively, and a module built with
  `organ`: without, `organ: true` throws a `ChiffException` of
  `ChiffError.missingData`.
- **Nothing runs beside the app**, as there are no isolates. `render` renders
  one sound at a time and goes back to the event loop before each, so that
  frames and input come through; `workers` has no effect. `measure()` and
  `peak()` mix the whole piece in one go, about 1 ms for each second of it.
- **One sound is the longest wait.** Most are a note. A line sung without a
  rest is one sound, however many notes it has. On a 2.1 GHz server, in Chrome
  at 48 kHz, once warm (the first sounds after loading take up to twice as
  long):

  | Sound | Wait |
  |---|---|
  | a flute's note of 1.6 s, of 30 s | 15 ms, 160 ms |
  | a line sung for 10 s, for 55 s | 50 ms, 410 ms |

- **A panic breaks the module** (`ChiffError.panic`): all else then throws a
  `StateError` until `loadChiff` has loaded it anew. Sessions, timelines and
  the like from before can only be disposed.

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

`LICENSE` holds the licences of every crate built into the library or the
web's module (chiff's MIT, chiff-organ's CC BY-SA 4.0, the MIT texts of
serde, wasm-bindgen and the others, and unicode-ident's Unicode-3.0) and the credits of the values fitted to
recordings and scores (`CREDITS.md` of the workspace and chiff-organ) in the
format Flutter shows on an app's licence page. It also names the crates
that only run while the library is built (serde's derive macro and its
dependencies), whose notices copies need not carry. `dart tool/licenses.dart`
writes it; a test checks it is current, so it fails when `cargo tree`'s list
of crates changes.
