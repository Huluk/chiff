# Order of checks

In which order chiff looks for what is wrong, so that a request that breaks several
rules gets the same [error](../errors.md) every time.

## A sound

A sound is checked in a fixed order, and the first rule it breaks is the
error returned:

1. The instrument plays this kind of sound (`Unsupported`); on the
   organ, after its stops and registration (step 3).
2. The instrument's options: a flute's vibrato (`InvalidVibrato`); a
   harpsichord's registration (`InvalidRegistration`); a
   voice's, as in step 4.
3. The organ: its stops given (`MissingData`), then its registration
   (`InvalidRegistration`), then whether it plays the sound (a hit is
   `Unsupported`), then the note or chord as below: a note's tongued onset
   (`Unsupported { .., Tongued }`) before its pitch.
4. The voice: a chord or hit is `Unsupported` (step 1); its vibrato
   (`InvalidVibrato`), its singer (`InvalidSinger`), its vowel
   (`InvalidVowel`: formants given outside the box, then formants not
   rising as sung), its `approach_for` below 0 (`InvalidApproach`);
   then a note as below: a tongued onset (`Unsupported { .., Tongued }`),
   its pitch, its length.
5. A note: a tongued onset is supported (`Unsupported { .., Tongued }`),
   then its pitch, its key, its length, its attack fraction, its emphasis
   (`InvalidEmphasis`, then `Unsupported { .., Emphasis }`).
6. A chord: each pitch in the order of `hz`, then its length, its
   accent (index, then boost), its emphasis (one per note, each in
   range, then supported), its spread.
7. A hit: nothing more; it has no pitch or length to check.

## A track

`Part::track` checks a track and its session in this order:

1. The session: its A4 (`InvalidA4`), its tuning (`InvalidTuning`);
   its rate is checked by `Session::new` (`InvalidSampleRate`).
2. The track's style on its instrument (`Unsupported`), before the
   events, which mean nothing without it; then a voice's options, as
   in step 4 above; then a harmony's tempo
   factor (`InvalidTempoFactor`).
3. Each event by its place in `events`: whether the style takes it
   (`InvalidEvent`), its start, gain and weight, its keys
   (`InvalidKey`), the level-1 checks of the sound it plays (of a
   natural onset where its join is not supported), their `at` naming
   the event, then what the planner cannot do with it
   (`Unsupported`): a note's join, a harmony's chord with an accent,
   a falling direction or offsets.
   What is wrong in the input comes first, then the data missing, then
   what is not supported. Then in a melody the notes by start, one
   starting before the one before it ends (`InvalidEvent`).
4. The track as a whole: the instrument's options (`InvalidVibrato`),
   then the track's own gain (`InvalidGain` with `at: None`), then on the cello
   whether a hand can hold a harmony (`UnreachableChord`) and its slurs
   (`Unsupported { .., Slur }`).
