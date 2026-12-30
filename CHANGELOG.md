# Changelog

What someone calling chiff meets differently, one section per version of
`chiff` and `chiff-organ`, which are released together.

## Unreleased

- **More chords**: `ChordKind` has suspended seconds and fourths, added ninths, augmented and
  diminished seventh chords, and ninths, minor and major ones too; in JSON `"sus2"`,
  `"sus4"`, `"add9"`, `"aug"`, `"dim7"`, `"9"`, `"m9"` and `"maj9"`
  ([guide](doc/arranging.md#kinds-of-chord)).
- **Chords over another bass**, as D/F♯: `Chord::bass`, in JSON `"bass"`. A guitar's strums
  and grips and the voicings play it; the hands do not look at it.
- **Minor sixth chords lie lower on the guitar**: C, C♯, B♭ and B minor sixth, in strums and
  grips, at the first four frets instead of the sixth to the ninth.
- **A guitar plays a chord on the strings a hand would grip it on**, where it skipped one of
  them before, as in C♯ diminished: its tone changes a little. All other chords, notes and
  runs sound as before. The guitar's `revision` is 9.
- **The organ's upper stops are louder**, as on a recorded organ, and by how much changes along
  the keys: the Octave, the Quint and the Superoctave. `LIGHT`, `BRIGHT`, `PLENUM` and `FULL`
  sound brighter, most from the middle of the keyboard up. The organ's `revision` is 10.
- **The organ has a Krummhorn 8′**, a thin, nasal reed for melodies: `OrganStop::Krummhorn8`, in
  JSON `"krummhorn_8"`, alone as `Registration::KRUMMHORN`
  ([guide](doc/instruments/organ.md#stops)). In Rust
  a list of all stops or presets gets longer by one.
- **The organ's flue pipes sound alive**: each overtone wavers a little on its own, each pipe
  has some wind, and each key a character of its own, as recorded. Most is heard in the low
  notes. The Trumpet and the Oboe alone are as before.
- **The organ has a Bourdon 16′ and a Flute 4′**: `OrganStop::Bourdon16`, an octave below the
  key, and `OrganStop::Flute4`, a Koppelflöte; in JSON `"bourdon_16"` and `"flute_4"`. Two
  presets use them: `Registration::FULL`, the plenum over the Bourdon, and
  `Registration::FLUTES` ([guide](doc/instruments/organ.md#stops)). The other registrations
  sound as they did.
- **The organ's stops sound closer to a recorded organ**: the Octave, the Quint and the
  Superoctave have voices of their own instead of the Principal's, and the Gedackt is
  measured anew, a little rounder. The Principal, the Mixture and the reeds are as before
  where they sound alone. `chiff_organ::CREDITS` no longer names the two positives of the
  Musikinstrumentenmuseum Leipzig: whoever ships this version need not credit them.
- **Notes are heard when they are written.** In runs and tracks every note now begins as much
  sooner as its instrument takes to be heard: a flute up to 150 ms, a harp 20 ms, a
  harpsichord hardly at all. Tracks of different instruments are in time with each other. A
  piece therefore starts a little before its 0:00. `Timeline::lead_in` and
  `Samples::lead_in` give how many samples
  ([guide](doc/concepts.md#when-a-note-is-heard)). If you play a click or a picture along,
  start it that much after the mixer. `Timeline::held` and `sample_at` count the lead-in, so
  a repeat now goes to `held` minus `lead_in`. `revision` is 5 for the cello, 7 for the flute
  and the clarinet, 8 for the organ, 10 for the voice. Single notes, chords and hits sound as
  before, and so do the runs of the guitar.
- **Rolled chords in a track end on the beat**, or wherever you like: by default the highest
  note is heard at the chord's time, so a rising roll now begins before it.
  `TrackChord::on_beat` puts the first or the last note there instead
  ([guide](doc/tracks.md#rolled-chords)). In JSON `"on_beat"`.
- **The lead-in in C, Dart and JavaScript**: `chiff_timeline_lead_in` and
  `ChiffSamples.lead_in`, which makes the struct larger: compile against the new `chiff.h`.
  `leadIn` in Dart and JavaScript, on the timeline, on what `render` returns and on
  JavaScript's `ChiffPlayer`.
- **When a single sound is heard**: `Renderer::attack_point` gives the time from a note's
  first sample to where it is heard, as a string slips off the finger or a flute finds its
  tone, `Renderer::attack_points` that of each note of a chord, and `Hit::attack_point_of`
  that of a hit ([guide](doc/concepts.md#when-a-note-is-heard)). In Rust for now.
- **The organ has a swell box**: `Organ::swell` closes its shutters, `Swell::percent` from 100,
  open, to 0, closed, and the organ gets quieter and duller
  ([guide](doc/instruments/organ.md#swell-box)). In JSON `"swell"`. Without it nothing
  changes. `chiff_organ::CREDITS` names one more source.
- **A piece can sound in a room**: `Timeline::room` puts a timeline in a small room, a
  concert hall or a wooden church, as much of it as you like from 0 to 1 ([guide](doc/timeline.md#a-room)).
  Without it nothing changes. In C `chiff_timeline_room` and error 39, in Dart `ChiffRoom`,
  in JavaScript `Timeline.room()`.
- **The harpsichord's thud is shorter**: the thud of key and jack at the start of a note
  fades in half the time and rings less like a room. Its `revision` is 8.
- **Playing live**: `Live` and `LivePlayer` sound a key as it goes down and let it go when it
  comes up, on all instruments but the cello, the voice and the percussion
  (`Capability::Live`). In `chiff-midi`, `LiveInput` reads a MIDI keyboard, and the program
  `chiff-play` plays from one. In Rust for now ([guide](doc/live.md)).
- **The harp has an emphasis**: on both harps a note, and each note of a roll, played
  strongly is brighter and dies away sooner, gently duller and longer
  ([guide](doc/instruments/harp.md#emphasis)). `Capability::Emphasis` is now supported on it.
  At 0 nothing changes. `improvise::expression` therefore sets emphases on the harp too, and
  a MIDI part's velocities change its tone.
- **The clarinet takes an emphasis**, from a dark pianissimo to a reedy fortissimo, on
  notes and in tracks. `improvise::expression`, notes read from MIDI and playing live use it
  by themselves, so there loud and soft notes of a clarinet now differ in tone too. Without
  an emphasis it sounds as before.
- **The cello sounds softer and more alive**: closer to a recorded cello in
  tone, quicker to speak after a rest, with a calmer top, more body, and a
  vibrato no longer the same from note to note and swing to swing. Its bow
  scratches a little as it turns, no two times alike, and in a run it stays on
  the string through rests of up to 300 ms, which are no longer silent. Its
  `revision` is 4.
- **The cello phrases a run by itself**, by its notes: phrases rise to a climax and
  fall, each note grows into the next, the last of a phrase fades, and so do
  detached notes. The notes of a run are therefore no longer all equally loud. A
  single note is played as before, but for one shorter than 0.3 s, which speaks sooner,
  as in a run.
- **The cello plays melody tracks** (`Style::Melody`), phrased over the whole tune, with
  accents by weight, `improvise::expression` and ornaments, which stay on one bow. In quick
  passages the bow turns every 2 s at the latest. A harmony is still `Unsupported`.
- **The cello's usual ornaments are `OrnamentStyle::Galant`**, not `Classical`: its trills
  are slower, gather pace and come only on notes long enough for them, and the bow presses on a
  leaned note and eases into the one it leads to. On other instruments nothing changes.
- **A run on the cello rings out** also where it ends with a rest shorter than its
  release of 600 ms, which cut it off. In a track the bow leaves the string where the
  note ends; it went on under the release.
- **The guitar and the cello keep their strings at any A4**: in a track their open
  strings are tuned to the session's A4. At 415 Hz an open chord was fretted, and the
  cello's open strings were played on the one below. At 440 Hz nothing changes, nor does a
  sound rendered without a session. Where a Scala keyboard map sets the pitch, they follow
  the map.
- **The piano's other strings are in tune with its notes**: those that ring along with
  the pedal down follow the session's A4 and tuning. They were always in equal
  temperament at 440 Hz, 32 cents too high at 432 Hz. In that tuning nothing changes, nor
  does a sound rendered without a session.
- **Hammer-ons and pull-offs on the guitar**: it plays runs (`Sound::Run`). A
  `Join::Slur` up is a hammer-on, down a pull-off, on the string that sounds;
  `Join::Auto` plucks every note. `Capability::Run` and `Capability::Slur` are now
  supported on it, and in tracks `Onset::Natural`. Its other sounds are as before.
- **Repeated notes on the harpsichord, the piano and the guitar follow on without a
  hole**: a note is let go 20 ms before its repeat instead of 50, and its release
  goes on under the repeat, also with the piano's pedal down. `NoteEnd::Fade` and
  strums stay as they were.

- **Ornaments on the flute and the clarinet keep the tongue**: a note that is tongued
  still is with a trill, a mordent, a turn, a shake or a note leaned on, and the notes
  of the ornament are slurred to its first, however long. Cuts, strikes and rolls stay
  slurred, as Irish players part notes by them. The note after an ornament keeps its
  tongue too.
- **Ornaments on the organ speak**: their notes are held legato whatever the touch, as
  `Detached` and `Articulated` ended them before the pipes spoke, and as loud as the note.
- **Ornaments that close a phrase**: `OrnamentStyle::Galant` (`"galant"`) chooses over the
  whole tune, after Quantz's flute book of 1752: closing trills, long notes leaned on,
  now and then a half trill, a mordent or a turn. **It is now the usual style of the
  flute and the clarinet**; ask for `Classical` to have the trills and
  mordents of before. `Ornament::ClosedTrill` (`"closed_trill"`) is a trill to the end of
  the note with the two notes that lead into the next.
- **An organist's ornaments**: `OrnamentStyle::Hymn` (`"hymn"`) leaves the tune plain and
  leads from line to line with short runs, as organ books of the 18th century ask for.
  **It is now the usual style of the organ**; ask for `Classical` to have the trills and
  mordents of before. `OrnamentStyle::Coloured` (`"coloured"`) is for a tune alone on a
  stop of its own, as rich as chorale preludes of Buxtehude and Bach.
- **Slower trills, mordents and turns on the organ**: up to 125 ms a note instead of 70 or
  94, so that its pipes speak in full.
- **A harpsichordist's ornaments**: `OrnamentStyle::Harpsichord` (`"harpsichord"`) has
  trills where the tune comes down, mordents and notes leaned on where it goes up, and some
  in the bass, as often as F. Couperin, J.-Ph. Rameau and J. S. Bach wrote them. **It is now the usual style of the harpsichord**; ask for
  `Classical` to have the trills and mordents of before. `Ornament::PortDeVoix`
  (`"port_de_voix"`) leans on a note from below and bites it with a mordent.
- **A note leaned on repeats the note before it**, where that is a semitone or a tone away
  on that side: an A after a G sharp is leaned on from G sharp, no longer from the G of the
  scale.
- **Ornaments on the harpsichord are as loud as the note**, as its keys cannot play
  softer; the notes added were 3 dB down. On a weak beat only the last note of an ornament
  is held short, no longer each, and closing and half trills stay quick on a long note.
- **Runs**: `Ornament::Run { notes, parts }` (`{"run": {"notes": 3, "parts": 8}}`) leads
  from a note into the next by the scale.

- **The key of a tune**: `chiff::arrange::key` guesses it for a `Tune`, major,
  minor or Dorian, and goes by the key signature where `Tune::signature` gives one.
  In C it is `chiff_arrange_key`, in Dart and JavaScript `findKey`, and in JSON a
  tune may have a `signature`. Of fewer than six notes the first is rather the tonic.
  `TuneError::Signature` refuses more than 7 sharps or
  flats. `track_key`, once `guess_key`, still tells major from minor alone.

- **Voicings**: `chiff::arrange::voicings` says which MIDI keys to play a row of chords
  on, the root in the bass and each chord near the one before. It needs no melody, bars
  or key. In C it is `chiff_arrange_voicings`, in Dart and JavaScript `findVoicings`.

- **Fingerstyle guitar**: `chiff::arrange::fingerstyle` puts a bass and broken chords under
  a guitar's tune, on strings and frets that one hand can hold. In C it is
  `chiff_arrange_fingerstyle`, in Dart and JavaScript `arrangeFingerstyle`, and a track in
  a request takes `"fingerstyle"`.

- **A guitar's strums**: `chiff::arrange::strums` has a guitar accompany a `Tune` by its
  chords, by the metre of each bar, and `grip` gives the keys it plays a chord with. In
  tunings other than equal temperament it strikes two strings that sound clean. In C they
  are `chiff_arrange_strums` and `chiff_arrange_grip`, in Dart and JavaScript
  `arrangeStrums` and `findGrip`. `TuneError::From` refuses strums that start too far from
  the tune.

- **One call for each question in `chiff::arrange`** (Rust; what they do is as before):

  | Before | Now |
  |---|---|
  | `right_hand(track, &bars, amount, &harmony)` | `right_hand(track, &bars, RightFigure::Fuller { amount }, &harmony)` |
  | `right_hand_in(track, &bars, figure, &harmony)` | `right_hand(track, &bars, figure, &harmony)` |
  | `RightFigure::usual(..)`, `None` on the piano | a `RightFigure`, `Fuller { amount: 0.5 }` there; the type is no longer `Eq` or `Hash` |
  | `ornaments(&track, &bars, style, amount)` | `ornaments(&track, &bars, style, amount, None)` |
  | `ornaments_over(&track, &bars, style, amount, &harmony)` | `ornaments(&track, &bars, style, amount, Some(&harmony))` |
  | `guess_key(&track, &bars)?` | `track_key(&track, &bars)?`, `None` without a note instead of `HandError::NoNotes`, which is gone |
  | `harmonize(&track, &bars, key)?` | `Harmony::new(key, track_chords(&track, &bars, key)?)` |

  In Dart and JavaScript `arrangeOrnaments` is now `findOrnaments`. C and the JSON are
  unchanged.

## 0.2.0

A breaking release. Tracks are now played by a timeline instead of being
planned and mixed by the caller, every note has a release after its length,
and the new feature `arrange` writes accompaniments.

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
- The harp's strings are those of recorded harps, over a board that rings with
  them: duller and warmer than in 0.1. Neighbouring strings differ a little, as on
  a harp.
- The harp uses the seed: each one plucks the string a little differently. In a
  track all notes have the track's seed unless you set `Variation::PerSound`,
  which plucks every note anew and renders more, as no two notes share a sound.
- The piano and the guitar take an emphasis, which changes the timbre and not
  the level.
- Every instrument but the percussion plays `Sound::Release`.
- With `NoteEnd::Fade` a harp's string plucked again sounds on up to the new
  pluck, in a melody and in a harmony with a lead. In 0.1 it was silent for
  about 55 ms before.
- Most notes render faster, by up to six times.

### New in Rust

- **A cello**: `Instrument::Cello`, bowed, with a `vibrato`. It plays notes and
  runs, slurred or on a new bow, and tracks of single notes, no melodies yet.
  Its sound will still change. Only in Rust so far: not in the C interface,
  JSON, Dart, JavaScript or MIDI.
- `Timeline`: `estimate`, `measure` and `peak` for its loudness, `held` for
  where its last note is let go, `render_next` and `ready` to render ahead,
  `sharing` to use another timeline's sounds.
- `improvise::expression` and `improvise::rubato` shape a track as a player
  would; `split_hands` guesses a pianist's hands; `play_ornaments` plays
  trills, mordents, turns, cuts, strikes and rolls, shakes and other ornaments
  of harpists, second voices and chords.
- `Timeline::stereo` mixes in stereo, and `Part::pan` places a part in it. Mono
  stays the default.
- `chiff::arrange`, with the new feature `arrange`: `left_hand` and
  `right_hand` write an accompaniment for a melody, in a key and chords given
  or found by `guess_key` and `harmonize`. `chords` and `downbeat` find the
  chords and the first bar line of a tune read from a score.
- `right_hand_in` adds a voice of its own under the melody, on the piano, the
  harpsichord, the organ and the harp: `RightFigure::SecondVoice` in thirds and
  sixths, `MovingVoice` that runs on as in Bach's Orgelbüchlein, `Suspensions`, or
  `LuteStyle`, chords broken and left to ring, usual on the harpsichord.
- Nine left hands to choose from, `Figure`, and a usual one for each instrument.
  For harps there are `OpenChords`, wide chords let ring with a figure that rises
  where a phrase ends, usual on the concert harp; `StrongAndWeak`, a bass and a
  rolled chord on the strong beat and a softer one on the weak, usual on the folk
  harp; `Rising` and `OpenFifths`.
- `chiff::arrange::ornaments` chooses where to ornament a melody, and
  `ornaments_over` does so over chords you know. Harps have a style of their own,
  `OrnamentStyle::Harp`: closing shakes, second voices and rolled chords as a
  harpist plays them, chosen over the whole track, so pass a song as one. An amount of 0.33 is recommended there.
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
  their numbers. New are 34 for a tune, 35 for a MIDI file, 36 for a hand that
  cannot be written, 37 for a pan and 38 for a stereo setting.
- `chiff_timeline_add_audio` takes a `pan` after `gain_db`: pass 0.0 for the
  middle.
- A track in a request takes `"right_hand"`, `"left_hand"`, `"expression"` and
  `"ornaments"`, which add the notes and the playing that `chiff::arrange` and
  `chiff::improvise` make up. The harp's ornaments fit a song best with its
  `"harmony"`, at least the key. `"right_hand"` takes a `"figure"`, one of the
  voices above.
- `chiff_arrange_ornaments` (`arrangeOrnaments`) returns the ornaments chosen
  for a track, in the form `"given"` takes: have them chosen for a whole song and
  play it in parts.
- New: `chiff_rubato_…`, `chiff_arrange_…`, `chiff_midi_…` for MIDI files,
  `chiff_mixer_channels`, and a timeline's `stereo`, `sharing`, `render_next`,
  `ready`, `estimate`, `measure`, `held` and `peak`.

### JavaScript

New: a package for the browser in `js/`, chiff as WebAssembly and a player.
It is not published.

## 0.1.0

The first version, 2026-12-24.
