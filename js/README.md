# chiff for JavaScript

chiff in the browser: a player that renders pieces in a worker and plays them
in an AudioWorklet, and the synthesis itself as classes. Not published; built
from this repository.

## Playing a piece

```js
import { ChiffPlayer } from "chiff";

const context = new AudioContext();
const player = await ChiffPlayer.create(context);
player.node.connect(context.destination);

await player.load({
  tracks: [
    {
      instrument: { harp: {} },
      style: "melody",
      events: [
        { note: { pitch: { key: 72 }, start: 0, length: 500000 } },
        { note: { pitch: { key: 76 }, start: 500000, length: 500000 } },
      ],
    },
  ],
});

button.onclick = async () => {
  await context.resume(); // browsers want a click before sound
  player.play();
};
```

- A track is [JSON](../doc/dev/json.md#sessions-and-tracks), as an object: times
  in µs, an improvised `right_hand`, `left_hand`, `fingerstyle`, `expression`, `ornaments`
  and `unevenness` included.
- `session` sets A4 and the tuning, `rubato` one timing for all tracks, taken
  from the track `from`, and `audio` adds finished sounds
  ([types](src/player.d.ts)).
- `play()`, `pause()`, `seek(seconds)`; `position`, `duration`, `playing`; `leadIn`, the
  `position` at which [0:00 falls](../doc/timeline.md#where-000-is);
  the events `ended` and `error`; `close()`.
- A piece chiff refuses rejects `load` with a `ChiffError`: its `code` is the
  C interface's in lower case (`"invalid_key"`), its `track` and `event`
  where the error lies, where known. If chiff itself breaks, the code is
  `"panic"`; if the module cannot be loaded, `"not_loaded"`. The next `load`
  starts afresh after either.
- The player renders ahead: what is needed next first, then the rest of the
  piece while it plays. All its sounds stay in memory until the next `load`.

The page has to be served over HTTPS or from localhost, as AudioWorklets ask
for. No other headers are needed: there is one worker and no shared memory.

The [Dart package](../dart/README.md#on-the-web) runs on the same module.

## The synthesis itself

```js
import { init, render } from "chiff";

await init();
const { samples, held, leadIn } = render(
  { note: { instrument: { flute: {} }, hz: 440, length: 500000 } },
  48000,
);
```

`render`, `Session`, `Timeline`, `Mixer`, `Rubato`, `Audio`,
`arrangeLeftHand`, `arrangeRightHand`, `arrangeFingerstyle`, `arrangeStrums`, `findOrnaments`,
`findChords`, `findGrip`, `findKey`, `findVoicings`, `findDownbeat` and
`readMidi`
([MIDI files](../doc/dev/json.md#midi-files)) are the Rust API's;
`Session.render(track)` gives a single track's samples at once,
`Timeline.stereo()` puts one in [stereo](../doc/timeline.md#stereo),
`Timeline.room("church", 0.5)` in a [room](../doc/timeline.md#a-room),
`Timeline.leadIn` is the sample [0:00 falls on](../doc/timeline.md#where-000-is);
`wasm/chiff.d.ts` describes them once built. They block until done, so call them in a worker where it matters. Each
object holds memory of the module until `free()`, `using` or the garbage
collector frees it.

## Building

```sh
js/build.sh        # or js/build.sh organ
cd js && npm ci && npm test
```

The script needs rustup and the `wasm-bindgen` command of the version in
`Cargo.lock`; it says how to install it. It writes `js/wasm`, which git
ignores: the module is 1.4 MB, 0.4 MB compressed with Brotli. It uses SIMD:
Chrome 91, Firefox 89 and Safari 16.4 or later. A bundler has to
understand `new URL("./worker.js", import.meta.url)`.

The tests play in Chrome, or in the Chromium that `CHIFF_CHROMIUM` names.
Other browsers are not tested yet.

## Licence

MIT; what a page that ships the module must credit, and what changes with the
organ, is in [chiff-wasm's README](../crates/chiff-wasm/README.md#licence),
beside the [credits](../CREDITS.md) of the values fitted to recordings and
scores.
