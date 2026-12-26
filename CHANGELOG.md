# Changelog

What someone calling chiff meets differently, one section per version of
`chiff`, `chiff-organ`, `chiff-arrange` and `chiff-midi`, which are released
together.

## 0.2.0

A breaking release. Tracks are now played by a timeline instead of being
planned and mixed by the caller, every note has a release after its length,
and there are two new crates: `chiff-arrange` writes accompaniments, and
`chiff-midi` reads MIDI files.

### Changes that need yours

- **Plans and clips are gone.** Add a track to a `Timeline` with
  `Part::track(&session, &track)` instead of planning it, and pull a `Mixer`.
  This removes `Plan`, `Clip`, `ClipId`, `Placement`, `Skip`, `Glide`,
  `GoesOn`, `TrackFade`, `Session::plan`, `Session::plan_all`, `Part::plan`,
  `Renderer::render_clip`, `Error::InTrack` and `Error::InvalidClip`. For
  `Plan::samples` use `Part::samples`, for `Plan::loudness`
  `Timeline::estimate`.
- **A length is how long a note is held.** Its release follows, so
  `Samples::samples` is longer than the length asked for, by 20 ms on the
  plain tone and up to 2 s on the piano's highest notes. The new
  `Samples::held` says where the sound is let go: start what follows there.
- **Tracks let their notes go by default**: `NoteEnd::Release` is the default
  now. `NoteEnd::Fade` keeps the timing of 0.1.
- **`GuitarStrings` is `GuitarKind`**: `Steel` is `FlatTop`, `Nylon` is
  `Classical`, and there is an `ArchTop`. The method and the field `strings`
  of `Guitar` are `kind`.
- **`Chord::natural_offsets`** takes the emphasis of each note, `&[]` for
  none.
- **`Session::retune` and `Session::current_tuning` are gone**: make the
  session anew with `Session::tuning`, and keep the tuning you gave.

### Sound

Every instrument but the claves and the metronome sounds different from 0.1,
and its `revision` is higher: make sounds you keep anew. A seed draws other
noise, and another person for the voice.

- New kinds: an upright piano (`PianoKind`), a folk harp (`HarpKind`), an
  arch-top guitar (`GuitarKind`) and the harpsichord's stops
  (`HarpsichordRegistration`), which by default plays both 8′ and the 4′.
- The piano has a pedal: `Piano::pedal` for a sound, `Track::pedal` for a
  track.
- The piano and the guitar take an emphasis, which changes the timbre and not
  the level.
- Every instrument but the percussion plays `Sound::Release`.
- Most notes render faster, by up to six times.

### New in Rust

- `Timeline`: `estimate`, `measure` and `peak` for its loudness, `held` for
  where its last note is let go, `render_next` and `ready` to render ahead,
  `sharing` to use another timeline's sounds.
- `improvise::expression` and `improvise::rubato` shape a track as a player
  would; `split_hands` guesses a pianist's hands; `play_ornaments` plays
  trills, mordents, turns, cuts, strikes and rolls.
- `chiff-arrange`, a new crate: `left_hand` and `right_hand` write an
  accompaniment for a melody, in a given key and chords or guessed ones,
  `ornaments` chooses where to ornament it, and `chords` and `downbeat` find
  the chords and the first bar line of a tune.
- `chiff-midi`, a new crate: `read` gives a MIDI file's parts, bars and metres,
  and each part as a track.
- `Lead::Equal` plays every note of a harmony at its own gain, and
  `improvise::emphasis_for` gives the emphasis that goes with a gain.

### C and Dart

Neither is published; they are built from this repository. The Dart package
also runs on the web, once `loadChiff` has loaded chiff as WebAssembly.

- `chiff_timeline_add_track` (`ChiffTimeline.addTrack`) takes the place of
  `chiff_timeline_add_plan`. Gone from `chiff.h` are `ChiffPlans`,
  `chiff_plan`, `chiff_plan_all`, `chiff_plans_json`, `chiff_render_clip`,
  `chiff_plans_free` and `chiff_revision`; from Dart the plan types,
  `mixSpan` and `revision`.
- `ChiffSamples` has a new field `held`, so code that uses it has to be
  compiled again. Dart's `render` returns `Rendered`, with `samples` and
  `held`.
- In a request a guitar takes `"kind"`, not `"strings"`, and a track's
  `"note_end"` is `"release"` by default.
- The error codes 28, 29 and 31 are gone and not used again; the others keep
  their numbers. New are 34, for a tune that chords cannot be found for, and
  35, for a MIDI file that cannot be read.
- New: `chiff_rubato_…`, `chiff_arrange_…`, `chiff_midi_…`, and a timeline's `sharing`,
  `render_next`, `ready`, `estimate`, `measure`, `held` and `peak`.

### JavaScript

New: a package for the browser in `js/`, chiff as WebAssembly and a player.
It is not published.

## 0.1.0

The first version, 2026-12-24.
