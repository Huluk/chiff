# chiff: architecture

A map of the code: the crates, their modules and the main decisions,
each linked to the page that explains it. The API itself is documented
in rustdoc, its types and functions listed in
[doc/interface](doc/interface); how to use it is in the pages under `doc/`, listed in the
[README](README.md#documentation), and how it works inside in those under
[`doc/dev/`](doc/dev/README.md).

## Crates

| Crate | What | Licence |
|---|---|---|
| `crates/chiff` | the models, the API, and with the feature `arrange` what writes notes to play | MIT |
| `crates/chiff-organ` | measured organ stops, optional | code MIT, data and `tests/planner.txt` CC BY-SA 4.0 ([README](crates/chiff-organ/README.md)) |
| `crates/chiff-midi` | reads MIDI files into tracks for chiff to play; not published yet | MIT ([README](crates/chiff-midi/README.md)) |
| `crates/chiff-play` | plays the instruments from a MIDI keyboard, by cpal and midir; outside the workspace, as only it needs a sound device; never published | MIT ([README](crates/chiff-play/README.md)) |
| `crates/chiff-json` | what the interfaces to other languages share: requests read from JSON, notes written as JSON, error codes; never published | MIT ([README](crates/chiff-json/README.md)) |
| `crates/chiff-c` | the C interface: `include/chiff.h`, static and dynamic library | MIT ([README](crates/chiff-c/README.md)) |
| `crates/chiff-wasm` | the JavaScript interface: the Rust API as WebAssembly, by wasm-bindgen; never published | MIT ([README](crates/chiff-wasm/README.md)) |
| `js` | the JavaScript package `chiff`: chiff-wasm, and a player with a worker that renders and an AudioWorklet that plays | MIT ([README](js/README.md)) |
| `dart` | the Dart package `chiff`: over the C interface, built from source by a build hook, and on the web over chiff-wasm | MIT, its `LICENSE` with those of the crates built in; every build embeds chiff-organ's data, so its credit applies to every app that ships it ([README](dart/README.md)) |
| `crates/chiff-tune` | tuning chiff's constants to recordings; a tool, never published | MIT ([README](crates/chiff-tune/README.md)) |
| `crates/chiff-check` | compares chiff's sounds between versions and platforms, and writes `doc/interface`; a tool, never published | MIT ([README](crates/chiff-check/README.md)) |
| `tuning/cello` | the cello's recipe (`tune-cello`): its strings and wood, and its playing beside a cellist's; never published | MIT ([README](tuning/cello/README.md)) |
| `tuning/cello-pizzicato` | the recipe of the cello's plucked strings (`tune-cello-pizzicato`); never published | MIT ([README](tuning/cello-pizzicato/README.md)) |
| `tuning/chords` | the recipe of the chords `chiff::arrange` finds (`tune-chords`), with the songs it is fitted to; never published | MIT ([README](tuning/chords/README.md)) |
| `tuning/clarinet` | the clarinet's recipe (`tune-clarinet`): its bass and B♭ kinds; never published | MIT ([README](tuning/clarinet/README.md)) |
| `tuning/flute` | the flute's recipe (`tune-flute`): what emphasis changes; never published | MIT ([README](tuning/flute/README.md)) |
| `tuning/guitar-slurs` | the recipe of the guitar's hammer-ons and pull-offs (`tune-guitar-slurs`); never published | MIT ([README](tuning/guitar-slurs/README.md)) |
| `tuning/guitar-palm` | the recipe of the guitar's palm mutes (`tune-guitar-palm`); never published | MIT ([README](tuning/guitar-palm/README.md)) |
| `tuning/piano-pedal` | the recipe of the piano's half pedal (`tune-piano-pedal`); never published | MIT ([README](tuning/piano-pedal/README.md)) |
| `tuning/harp` | the harp's recipe (`tune-harp`): the strings and the release of both kinds; never published | MIT ([README](tuning/harp/README.md)) |
| `tuning/harpsichord` | the harpsichord's recipe (`tune-harpsichord`), its release so far; never published | MIT ([README](tuning/harpsichord/README.md)) |
| `tuning/harpsichord-stops` | the recipe of the harpsichord's stops (`tune-harpsichord-stops`); never published | MIT ([README](tuning/harpsichord-stops/README.md)) |
| `tuning/harpsichord-ornaments` | the recipe of how often a harpsichordist plays which ornament (`tune-harpsichord-ornaments`), with the voices it is fitted to; never published | MIT, the voices of F. Couperin's pieces CC BY 2.5 ([README](tuning/harpsichord-ornaments/README.md)) |
| `tuning/organ-solo` | the recipe of the runs among the ornaments and of an organ solo's (`tune-organ-solo`), with the tunes they are counted in; never published | MIT ([README](tuning/organ-solo/README.md)) |
| `tuning/right-hand` | the recipe of the voices `chiff::arrange` adds in the right hand (`tune-right-hand`), with the notes of the preludes they are counted in; never published | MIT ([README](tuning/right-hand/README.md)) |
| `tuning/upright` | the upright piano's recipe (`tune-upright`); never published | MIT ([README](tuning/upright/README.md)) |
| `tuning/flues` | the recipe of the organ's flue stops (`tune-flues`), written into chiff-organ; never published | MIT, what it writes CC BY-SA 4.0 ([README](tuning/flues/README.md)) |
| `tuning/reeds` | the recipe of the organ's Krummhorn (`tune-reeds`), written into chiff-organ; never published | MIT, what it writes CC BY-SA 4.0 ([README](tuning/reeds/README.md)) |
| `tuning/swell` | the recipe of the organ's swell box (`tune-swell`), written into chiff-organ; never published | MIT, what it writes CC BY-SA 4.0 ([README](tuning/swell/README.md)) |
| `tuning/rooms` | the recipe of the timeline's rooms (`tune-rooms`); never published | MIT ([README](tuning/rooms/README.md)) |
| `tuning/piano` | the piano's recipe (`tune-piano`), its release so far; never published | MIT ([README](tuning/piano/README.md)) |
| `tuning/voice` | the voice's recipe (`tune-voice`); never published | MIT ([README](tuning/voice/README.md)) |

`chiff` has no dependencies and no `unsafe`, and never depends on
`chiff-organ` or `chiff-midi`: it plays the notes it is given (the performance).
Its module `arrange` writes notes (the arrangement), only with the feature
`arrange`, off by default. It uses the rest of chiff, and nothing in the rest
uses it, which only review keeps so.
`chiff-json` adds serde for the JSON request.
`chiff-tune` reaches chiff's fitted constants through `chiff`'s cargo
feature `tuning`: off by default, unstable and outside semver.

## Modules of `chiff`

`crates/chiff/src/`:

- `sound.rs`: what is rendered: `Sound`, `Note`, `Chord`, `Hit`, a note's release, onsets, joins, accents, spreads, strengths.
- `instrument.rs`: `Instrument` with each instrument's options,
  `InstrumentKind`, `Capability`, `revision`; the parent of the models:
  - `instrument/<name>/`: one folder per model (`plain_tone/`,
    `piano/`, `harp/`, `harpsichord/`), its fitted constants beside its
    code.
  - The options of the voice are in `voice/mod.rs` (`Voice`, `VoiceBlend`),
    `voice/singer.rs` and `voice/phone.rs`, those of the organ in
    `organ/mod.rs` (`Organ`, `OrganTouch`), `organ/stops.rs` and
    `organ/data.rs`; the other files there do the work.
- `renderer.rs`: `Renderer`, `Data`, `Samples`; `renderer/check.rs`:
  whether a sound can be rendered; `renderer/render.rs`: a sound handed to
  its model, and let go after its length.
- `chord.rs`: chords of the piano, the harpsichord and the organ, their
  notes mixed and levelled as one, and their release.
- `error.rs`: `Error` and `DataSet`.
- `plan/`: level 2, the planner: `Session` (`session.rs`), `Track` and
  its events (`track.rs`), `Tuning` and `TuningTable` with Scala
  (`tuning.rs`), `Clip` and `ClipId` (`clip.rs`), notes joined into one
  clip (`legato.rs`), `Placement`,
  `Skip`, `Glide`, `GoesOn`, `TrackFade` (`placement.rs`), the styles'
  rules (`rules.rs`), a melody's notes one after another (`melody.rs`,
  the cello's bow by bow in `bowed.rs`),
  their accents by weight or by time (`accent.rs`), notes
  divided between a pianist's hands (`hands.rs`), ornaments played
  (`ornaments.rs`, a run by `runs.rs` with the numbers in `run_tables.rs`, generated by
  `tuning/organ-solo`), notes ending as
  their instrument lets them go (`release.rs`), and a guitar's in step with its ringing
  strings (`in_step.rs`), its slurs (`slurred.rs`); `Plan`
  in `mod.rs`; the mix formula (`mix.rs`); how loud a plan is
  (`loudness.rs`).
- `improvise/`: what a player adds to how a track is played, before it is
  planned. `mod.rs` is its whole interface, with the documentation; the rest
  does the work: an expression (`expression.rs`), a rubato shared by several
  tracks (`rubato.rs`), and what they share, the melody of a track
  (`melody.rs`).
- `timeline/`. The interface: `Timeline` and `Loudness` (`mod.rs`), `Part`
  (`part.rs`), `Mixer` (`mixer.rs`), `Stereo` (`stereo.rs`),
  `Room` (`room/mod.rs`). What does the
  work: parts added and their sounds shared (`add.rs`, `placed.rs`,
  `source.rs`), the sounds rendered on demand (`slot.rs`) and what is
  readable so far (`progress.rs`), the sum (`mixing.rs`), the peak limit
  (`limiter.rs`), the two sides of stereo (`sides.rs`), the room
  ([how](doc/dev/room.md)): its measured numbers (`room/recorded.rs`), what comes back
  (`room/tail.rs`) and its mix (`room/reverb.rs`, `room/fft.rs`), how loud it is
  (`level.rs`).
- `live/`: notes of unknown length ([how](doc/dev/live.md)). The interface: `Live`
  (`mod.rs`), `LivePlayer` (`player.rs`), `LiveEvent` and `LiveNote` (`event.rs`). What does
  the work: what is rendered, off the audio thread (`sounds.rs`), one note from its key going
  down to its end (`voice.rs`), how keys are slurred (`slurs.rs`), the peak limit (`limiter.rs`).
- `synth/`: the synthesis the models share (code moves here only once a
  second model uses it):
  - `additive.rs` (additive tones; in `additive/` their pitch, the levels
    of their partials, fast flutter, the partials summed and breath),
    `plucked.rs` (plucked strings),
    `modal_string.rs` (strings as banks of resonators), `let_go.rs`
    (their state at any sample, for a note let go there), `body.rs`
    (soundboard, swell, noise burst), `hit.rs` (hits of damped
    partials and noise), `run.rs` (melodies of an instrument of one note
    at a time), `filters.rs`, `loudness.rs`
    (ITU-R BS.1770), `curve.rs` (values fitted by note);
    `mod.rs`: fades, noise, the render rate.
- `time.rs`: `Micros` and sample counts.
- `math.rs`: `max` and `min` that keep NaN, and a pitch as a note;
  `pitch.rs`: keys (MIDI notes) and their pitches at A4 = 440 Hz;
  `random.rs`: the seeded random generator; `signal.rs`: levels.
- `fixtures.rs` (tests only), with `crates/chiff/fixtures/`: values
  tests expect.

### `chiff::arrange`

`crates/chiff/src/arrange/`, with the feature `arrange`. The interface, with its
documentation, is in these files:

- `mod.rs`: every function a caller has, each handed on to the file that does it.
- `harmony.rs`: keys and chords: `Key`, `Mode`, `Chord`, `ChordKind`,
  `Harmony`, which both hands play and neither looks for.
- `style.rs`: what a caller chooses from: `Figure`, `RightFigure`,
  `OrnamentStyle`.
- `bars.rs`: the bars a track is written in; `tune.rs`: a tune as its score has
  it, and `Metre`.
- `strums.rs`: a guitar's strums for a tune, `Strum` and `Strumming`, and what
  writes them; `strum_styles.rs`: `StrumStyle` and the strokes of each.
- `error.rs`: `HandError` and `TuneError`.

These do the work, and export nothing:

- `harmonize.rs`: chords for a track: its melody and bars read as a `Tune`, for
  `chords.rs`; `guess_key.rs`: its key or that of a tune, where not known.
- `left_hand.rs`: a left hand under a melody, the figures that play the chords;
  `voices.rs`: a hymn's lower voices; `bass.rs`: a bass that moves;
  `open_chords.rs`: chords let ring, for harps.
- `fingerstyle.rs`: the bass and broken chords a guitar plays under its own tune, each
  note on a string and in reach.
- `voicings.rs`: the keys to play chords on, each near the one before.
- `right_hand.rs`: notes under a piano's melody, in the hand that plays it;
  `right_figures.rs`: a voice of its own there, a second one or, in
  `moving_voice.rs` and `suspensions.rs`, one that moves or is held over, and in
  `lute_style.rs` chords broken and left to ring;
  `right_tables.rs`: the numbers for them, generated by `tuning/right-hand`.
- `hands.rs`: what these share: the notes of a track and the chord of each beat.
- `grips.rs`: how a guitarist grips the chords that `strums.rs` strikes.
- `ornaments.rs`: which notes get which ornament, as signs; how one is played
  is the planner's (`plan/ornaments.rs`). `harp.rs`: those of a harpist, and
  `galant.rs`: those after Quantz, the
  cheapest way through the whole tune, which `path.rs` finds; `harpsichord.rs`: what a
  harpsichordist likes to play where, on the same way, and `harpsichord_tables.rs`: how
  often, generated by `tuning/harpsichord-ornaments`; `form.rs`: where a
  tune comes to rest and what of it is played again. `organ.rs`: those of an organist, for
  a hymn and for a solo; `solo_tables.rs`: how often a solo has which, generated by
  `tuning/organ-solo`.
- `check.rs`: whether a tune can be read; `metre.rs`: its bars in ticks, and how
  strong each place in them is; `chords.rs`: chords for it in a key given;
  `downbeat.rs`: its first bar line.
- `places.rs`: the bars and halves of a tune that get a chord, and what is sung
  there; `chain.rs`: the likeliest chords for them; `chord_tables.rs`: the
  numbers for that, generated by `tuning/chords`, which reaches them through
  `tuning.rs` (cargo feature `tuning`, unstable and outside semver).

## Modules of `chiff-midi`

`crates/chiff-midi/src/`:

- `events.rs`: the bytes of a file, read into its notes and changes in ticks.
- `file.rs`: ticks as times, by the tempo, what each channel is set to where a
  note starts, and the bars.
- `part.rs`: one instrument's notes, and the track they make.
- `live.rs`: the messages of a keyboard, read as they come.
- `general.rs`: which of General MIDI's instruments chiff has.
- `error.rs`: why a file is refused.

## Modules of `chiff-json`

`crates/chiff-json/src/`:

- `lib.rs`: what the interfaces call.
- `request.rs`: the JSON request read into a `Sound`: `request/sound.rs`,
  `request/instrument.rs`;
  `request/track.rs`: tracks, with `track/session.rs`: sessions, and
  `track/played.rs`: expression, rubato and ornaments;
  `request/arrange.rs`: a left hand,
  notes for the right one and a guitar's accompaniment to write, a tune to find chords for and how to strum it.
- `written.rs`: notes, ornaments, chords and strums by `chiff::arrange`, written as
  JSON.
- `midi.rs`: a MIDI file read by `chiff-midi`, written as JSON.
- `failure.rs`: the error codes, and the track and event an error lies in.

## Modules of `chiff-c`

`crates/chiff-c/`:

- `src/lib.rs`: `chiff_render`, `chiff_last_error`, `chiff_free`,
  `chiff_organ_data`.
- `src/session.rs`: sessions, and where an error in a track lies;
  `src/rubato.rs`: a rubato;
  `src/timeline.rs`: audio and timelines; `src/timeline/mixer.rs`: mixers.
- `src/arrange.rs`: notes, ornaments, chords and strums by `chiff::arrange`,
  `chiff_arrange_…`; apart from the rest, so that they can become a library of their own.
- `src/midi.rs`: MIDI files, `chiff_midi_…`; `src/written.rs`: how it and the
  arrangement hand out JSON.
- `include/chiff.h`: the header, written by hand.

## Modules of `js`

`js/src/`, beside `js/wasm`, which `js/build.sh` writes:

- `player.js`: `ChiffPlayer`, on the page: it tells the other two what to do.
- `worker.js`: plans a piece, renders it ahead of what is played and sends it
  in chunks.
- `worklet.js`: plays the chunks on the audio thread.

## Modules of `dart`

`dart/lib/src/`:

- `render.dart`, `session.dart`, `timeline.dart`, `rubato.dart`, `arrange.dart`,
  `midi.dart`:
  the API, the same on every platform; `types.dart`: what it gives and throws.
- `native.dart` and `web.dart`: what the API is made of, the same declarations
  over the C interface (`bindings.dart`) and over chiff-wasm. The compiler
  picks one; nothing else imports `dart:ffi`, `dart:isolate` or
  `dart:js_interop`.

## Modules of `chiff-tune`

`crates/chiff-tune/src/`:

- `manifest.rs`: one TSV per corpus: source, licence, files with their
  checksums, singers and splits.
- `cache.rs` and `fetch.rs`: the local copy of the data, outside the
  repository, checked file by file.
- `provenance.rs`: against accidents: which rows a stage sees, what may
  be written.
- `inputs.rs`: a recipe's written-down choices (`inputs.toml`).
- `recipe.rs`: the stages fetch, measure, fit, emit, check and report.
- `verify/`: `chiff-tune verify`, chiff's sounds checked note by note
  ([README](crates/chiff-tune/README.md#verify)).
- `main.rs`: the commands.

## Decisions

- Two levels: sounds first, tracks and timeline later
  ([concepts](doc/dev/design.md#two-levels), [roadmap](doc/dev/roadmap.md)).
- Sounds are rendered whole, at note loudness (hits at hit loudness),
  without dynamics
  ([whole sounds](doc/concepts.md#whole-sounds),
  [loudness](doc/concepts.md#loudness)).
- Pitches in Hz, no tuning at level 1 ([pitch](doc/concepts.md#pitch)).
- Times in whole microseconds
  ([time and length](doc/concepts.md#time-and-length)).
- A note's length is how long it is held; on every instrument its release
  comes after it, in a melody after its last note and before a rest
  ([a note's length](doc/concepts.md#a-notes-length),
  [how notes join](doc/articulation.md#how-notes-join)).
- Every note of a track says whether it starts anew or joins the one before
  ([articulation](doc/articulation.md#how-notes-join)).
- Notes one after another only in tracks ([why](doc/dev/design.md#two-levels)); chords only as the guitar's
  strum, the harp's roll and keys struck together on piano, harpsichord
  and organ ([articulation](doc/articulation.md#which-instruments)).
- Accent boost at most 48 dB ([accents](doc/articulation.md#accents)).
- Silence is a sound ([concepts](doc/concepts.md#silence-is-a-sound)).
- Deterministic: bit for bit within a build and target, within 2^-20
  across targets; no I/O, threads or global state
  ([seeds and determinism](doc/concepts.md#seeds-and-determinism)).
- Measured data passed in, never global; fitted numbers as constants,
  large data as files compiled in
  ([measured data](doc/dev/design.md#measured-data)).
- A closed `Instrument` enum; models, filters and the random generator
  stay internal ([API conventions](doc/dev/design.md#api-conventions)).
- Errors, never panics, for a sound that breaks a rule
  ([errors](doc/errors.md)).
- C interface: what describes music as JSON, samples and the timeline as
  plain C, a hand-written header checked by a test
  ([JSON](doc/dev/json.md)).
- Checked against the version before, bit for bit, and between platforms,
  not against stored sounds ([testing](doc/dev/testing.md)).
