# Roadmap

What comes after the first version. The first version is level 1
([concepts](design.md#two-levels)) with strings and winds plus the
plain tone: piano, harp, harpsichord, guitar, flute, clarinet and the
plain tone ([instruments](../instruments/)). Version 0.1 also holds the
organ (with `chiff-organ`), level 2, the hits of the claves and the
metronome, and the voice, still unstable.

## Level 2: tracks and timeline

Built, in Rust, C and Dart: [the planner](planner.md) and
[the timeline](../timeline.md). The design as first written; where the two
pages differ from it, they hold:

Performers' notes over time, tuned by a table, planned into level-1
sounds with ids and mixed block by block on demand.

- `Session`: sample rate, A4 and the tuning table. Pitches as MIDI keys, or
  an exact MIDI number and cents for a pitch off the table.
- `Track`: one performer's events (start and length in µs, metric weight,
  strum stroke, emphasis) in one of four styles with their own rules
  for when notes start and end: one note or chord alone; a melody (one
  note after another: repeats, overlaps, organ touch, rests, accents);
  voices (overlapping notes grouped into chords, melody over harmony,
  two hands); strums.
- A `Timeline` renders the sounds of its tracks, each distinct one once,
  and its `Mixer` is pulled by `fill(&mut [f32])` and never allocates. It
  adds tracks at offsets and holds peaks to −1 dBFS by a 1 ms look-ahead
  rule, the same to the bit from any start.
- Mid-stream changes: sample rate, A4 or tuning, a new session;
  instrument or style, a new track; tempo stays with the caller
  (events in µs); dynamics per event, per track and per timeline entry.
- How piano, harp, harpsichord, guitar and plain-tone notes join
  (overlaps, repeats) is decided here, by when the note before ends.
- Rejected: times as f64 seconds (sample positions would depend on
  rounding); a cache inside chiff (state and I/O); plans and clips open to
  callers, who mixed them or kept them by id (nobody does since the
  timeline).

## Later versions

- **Voices**: the [voice](../instruments/voice.md) renders already, its
  interface unstable while it is tuned.
- **The voice's high band**: harmonics up to 10 kHz, fitted to VocalSet and
  still in the model, but not in the interface. Recorded singers have some
  40 dB below the total from 5 to 10 kHz, the voice next to nothing above
  6.5 kHz, which dulls it (a man's E and I most). It buzzes on a phone's
  speaker, heard 2026-12-19 and again 2026-12-23. To try: a quieter band;
  harmonics looser in phase, as singers' are, which gave no clearer sound by
  itself but was not tried against the buzz
  ([what was tried](tried.md#voice-the-high-band)). To do before it is public:
  the men's classical offsets fitted anew (12 to 19 dB too weak since their
  formants are 0.93 as high), and the band for the hum and for vowels given
  by their formants.
- **Percussion**: hits (`Sound::Hit`) of the
  [claves](../instruments/claves.md) and the
  [metronome](../instruments/metronome.md) render already. Recorded percussion (a cajón, a finger snap) stays
  the caller's.
- **Emphasis** on notes and on each note of a chord, from −1 to 1, that
  changes the timbre and never the level: the piano, the guitar,
  the harp, the flute and the clarinet have it ([articulation](../articulation.md#emphasis)). To do,
  fitted to recordings of its notes played softly and loudly: the voice.
  It stays separate from the chord's
  [accent](../articulation.md#accents) in dB, which is gain alone; a caller
  that wants a stressed beat combines the two.
- **Guitar**: slides; [palm mutes](../instruments/guitar.md#palm-mutes) played
  live; more [styles](../arranging.md#styles) of strums, such as swing and funk, bars that vary,
  and a choice for `fingerstyle`; strums
  voiced by the planner on the six strings as a hand would grip them; a
  thumb's strum measured, once recordings of one are at hand; a hand heard
  stopping the strings, as damping: a burst of noise at the recorded level
  sounds like percussion, so it is barely heard for now. Shinyguitar has 85
  recorded releases.
- **Piano**: a half pedal (`PianoPedal::percent`); a Yamaha grand's notes with the pedal at 64, 96
  and 127 of MIDI's 127 are at hand in the
  [Dataset for Analysing Effects of Piano Pedalling Techniques](https://zenodo.org/records/3242149)
  (CC BY 4.0), 96 sounding as 127; one pressed or lifted while a note sounds, the
  noise of the pedal and the soft pedal; recordings of its noises are at
  hand in the Salamander Grand Piano and the Knight of VCSL.
- **Dynamics** that change timbre, e.g. `Note::dynamic(..)`; level 1
  comes at note loudness.
- **The lead of a MIDI part guessed from the file**: a part plays its notes as
  loud as they stand unless the caller sets another lead. The file does not
  say reliably where it came from, but its chords do: where notes struck
  together differ in velocity, someone set their balance, and it stays; where
  all are the same, the highest note should lead. Compared within chords, as a
  score with dynamics varies over time but not within a chord; for each part.
  The caller can do this too, and better where it knows the source: Tontreffer
  can set the lead itself, with nothing new in chiff. To settle: whether the
  guess belongs in chiff at all or in Tontreffer; a tolerance for programs that
  vary velocities a little by themselves, tried on the reference files; a part
  with no chords tells nothing.
- **Playing live**: [there](live.md) in Rust, from a [MIDI
  keyboard](../../crates/chiff-play/README.md) too. To do: C, Dart and JavaScript; slurs on the
  flute, the clarinet and the guitar; the cello. Ornaments:
  those that begin with the note played, such as a short shake or a second voice,
  can be chosen as the key goes down. A chord rolled ahead of the beat would have
  to start on the key, and a closing shake needs the end of the phrase, which
  nobody knows yet: the player asks for it, by a pedal or a key set aside, and
  chiff picks one that fits. As a plugin.
- **A SoundFont**, for other users of chiff; not planned soon. An export, not a
  port: a tool renders the notes of the piano, the harp, the guitar and the
  harpsichord, which die away by themselves, into an SF2 file, about 40 MB for
  a mono piano at every third key and 15 s a note (an estimate). The flute, the
  clarinet and the organ would need loops, set by ear; the organ a file of its
  own under CC BY-SA. A font leaves out what the planner does, slurs and the
  variation of each note, and ornaments would be fixed in speed and interval, one
  sample for each; and recorded fonts are the more real note by note, so
  it would mostly be a way to try chiff; a demo page that plays a MIDI file
  shows more.
- **Each part apart, in one time and under one peak limit**: a mixer giving
  every track as a channel of its own, for engines that place sounds all around
  the listener and for callers that mix by themselves.
  [Stereo](../timeline.md#stereo) is there. Sound from all around stays with such
  engines (those of Apple, Android, browsers and games): telling front from back
  takes filters measured on heads, and the head followed.
- **Credits in code**: `chiff::credits()`, the data files' headers
  collected by `build.rs`, with a test checking `CREDITS.md` against
  them.
- **Bindings**: Python and a CLI, wrapping the Rust API or the C interface;
  [JavaScript](../../js/README.md) is there, to do: a demo page, tests in Firefox
  and Safari.
- **The Dart package's web module**, built and served by the app for now:
  bundled by the build hook once Flutter's data assets are stable
  (`package:data_assets` is experimental).
- **JSON Schema** of the C interface's [requests](json.md),
  for editors to check them and other languages to generate types from:
  written by hand and tested against the examples there. Undecided; adding
  it breaks no caller.
- **Compile features per instrument** are left out: one small library,
  and a feature matrix to test for little size gain. Additive,
  default-on features can be added later without breaking anyone.

Kept out of the public API: rendering only the start of a long tongued
note (a caching detail) and the wobble bass.
