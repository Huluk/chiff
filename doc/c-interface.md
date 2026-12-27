# C interface

`crates/chiff-c` builds chiff as a static and a dynamic library with the
header `crates/chiff-c/include/chiff.h`. Sounds and tracks are passed as [JSON](dev/json.md); the
samples come back as f32 in a buffer chiff owns until it is freed. The crate is `publish = false` until its
first release; the licences its libraries carry are in its
[README](../crates/chiff-c/README.md).

```c
#include "chiff.h"

ChiffSamples sound;
const char *json = "{\"note\": {\"instrument\": {\"harp\": {}},"
                   " \"hz\": 440.0, \"length\": 500000}}";
if (chiff_render(json, 48000, NULL, &sound) == CHIFF_OK) {
    /* sound.samples, sound.len: mono f32 at 48 kHz */
    chiff_free(&sound);
}
```

## Functions

- `int chiff_render(const char *json, uint32_t sample_rate, const
  ChiffData *data, ChiffSamples *out)`: renders the sound described by
  `json` at `sample_rate` into `out`. Returns `CHIFF_OK` (0) or an
  [error code](#error-codes). `data` is `NULL` or
  `chiff_organ_data()`, the organ's stops.
- `size_t chiff_last_error(char *buf, size_t cap)`: copies the calling
  thread's last error message into `buf` and returns the message's whole
  length.
- `void chiff_free(ChiffSamples *samples)`: frees what `chiff_render`
  put into `samples`.
- `const ChiffData *chiff_organ_data(void)`: the organ's stops of
  [`chiff-organ`](../crates/chiff-organ/README.md), static, never freed;
  `NULL` unless `chiff-c` is built with its cargo feature `organ`, off
  by default. The symbol is there in every build. Using it means
  crediting the sources and sharing the data under CC BY-SA 4.0
  ([its credits](../crates/chiff-organ/CREDITS.md)).
- [Sessions and tracks](#sessions-and-tracks): `chiff_session_new`,
  `chiff_session_free`.
- [Rubato](#rubato): `chiff_rubato_new`, `chiff_rubato_at`,
  `chiff_rubato_free`.
- [The timeline](#the-timeline): `chiff_audio_…`, `chiff_timeline_…` and `chiff_mixer_…`.
- [The arrangement](#the-arrangement): `chiff_arrange_left_hand`, `chiff_arrange_right_hand`,
  `chiff_arrange_ornaments`, `chiff_arrange_chords`, `chiff_arrange_downbeat`, `chiff_arrange_free`.
- [MIDI files](#midi-files): `chiff_midi_read`, `chiff_midi_free`.

## Ownership

- `json` is the caller's: NUL-terminated UTF-8, unchanged during the
  call, not kept after it.
- `out` is the caller's `ChiffSamples`; `chiff_render` overwrites it,
  without freeing what it held. On success it holds the samples, which
  chiff owns until the caller passes `out` to `chiff_free`; a sound of
  no samples is held as none (`samples` `NULL`, `len` 0). On failure
  it holds none.
- A `ChiffSamples` whose `samples` is `NULL` holds none, whatever `len`
  holds; chiff sets `len` to 0 wherever it sets `samples` to `NULL`.
  `chiff_free` sets it to hold none, does nothing for `NULL` or one that
  holds none (reading only its `samples` field), and must get exactly
  what a successful `chiff_render` put there, not freed since.
- `buf` is the caller's buffer of `cap` bytes. The message is copied
  NUL-terminated and cut to at most `cap - 1` bytes at a character
  boundary; nothing is written if `buf` is `NULL` or `cap` is 0. The
  message is cut where the result is `cap` or more: call with `NULL` and
  0 to learn the size to allocate (result + 1).
- Every `chiff_render` sets the calling thread's last message: empty on
  success. Its wording is for people and may change; the codes are the
  contract.

## Error codes

0 is success; every other value names one kind of failure: one per
variant of [`chiff::Error`](errors.md) and one per failure of the C
layer. The numbers are fixed from the first release: a value keeps its
meaning, new kinds get new numbers. **Unstable**: 18 to 20, the voice's
([unstable](instruments/voice.md) while it is still being tuned),
21, the key's, 22 to 32, those of tracks and the timeline, 33, the emphasis's, 34, the tune's, 35,
MIDI's, 36, a hand's, and 37 and 38, a pan's and stereo's, until 0.1; their
numbers are reserved, but what they refuse may change in
any release.

| Code | Name | Meaning |
|---|---|---|
| 0 | `CHIFF_OK` | success |
| 1 | `CHIFF_ERROR_NULL_ARGUMENT` | `json`, `out` or another pointer a call needs is `NULL`: a handle, `samples`, `chiff_timeline_peak`'s `peak` |
| 2 | `CHIFF_ERROR_INVALID_DATA` | `data` is neither `NULL` nor `chiff_organ_data()` (it is not read) |
| 3 | `CHIFF_ERROR_INVALID_UTF8` | `json` is not UTF-8 |
| 4 | `CHIFF_ERROR_BAD_JSON` | not JSON, or not a request of the [shape described](dev/json.md) |
| 5 | `CHIFF_ERROR_PANIC` | chiff panicked: a bug |
| 6 | `CHIFF_ERROR_INVALID_SAMPLE_RATE` | [`InvalidSampleRate`](errors.md#invalidsamplerate) |
| 7 | `CHIFF_ERROR_INVALID_PITCH` | [`InvalidPitch`](errors.md#invalidpitch) |
| 8 | `CHIFF_ERROR_INVALID_LENGTH` | [`InvalidLength`](errors.md#invalidlength) |
| 9 | `CHIFF_ERROR_INVALID_ONSET` | [`InvalidOnset`](errors.md#invalidonset) |
| 10 | `CHIFF_ERROR_ACCENT_OUT_OF_RANGE` | [`AccentOutOfRange`](errors.md#accentoutofrange) |
| 11 | `CHIFF_ERROR_INVALID_SPREAD` | [`InvalidSpread`](errors.md#invalidspread) |
| 12 | `CHIFF_ERROR_MISSING_DATA` | [`MissingData`](errors.md#missingdata) |
| 13 | `CHIFF_ERROR_UNSUPPORTED` | [`Unsupported`](errors.md#unsupported) |
| 14 | `CHIFF_ERROR_OTHER` | an error of a newer chiff that this interface has no code for |
| 15 | `CHIFF_ERROR_INVALID_BOOST` | [`InvalidBoost`](errors.md#invalidboost) |
| 16 | `CHIFF_ERROR_INVALID_VIBRATO` | [`InvalidVibrato`](errors.md#invalidvibrato) |
| 17 | `CHIFF_ERROR_INVALID_REGISTRATION` | [`InvalidRegistration`](errors.md#invalidregistration) |
| 18 | `CHIFF_ERROR_INVALID_SINGER` | [`InvalidSinger`](errors.md#invalidsinger) |
| 19 | `CHIFF_ERROR_INVALID_VOWEL` | [`InvalidVowel`](errors.md#invalidvowel) |
| 20 | `CHIFF_ERROR_INVALID_APPROACH` | [`InvalidApproach`](errors.md#invalidapproach) |
| 21 | `CHIFF_ERROR_INVALID_KEY` | [`InvalidKey`](errors.md#invalidkey) |
| 22 | `CHIFF_ERROR_INVALID_A4` | `InvalidA4` ([errors of a track](errors.md#errors-of-a-track)) |
| 23 | `CHIFF_ERROR_INVALID_TUNING` | `InvalidTuning` |
| 24 | `CHIFF_ERROR_INVALID_START` | `InvalidStart` |
| 25 | `CHIFF_ERROR_INVALID_GAIN` | `InvalidGain` |
| 26 | `CHIFF_ERROR_INVALID_WEIGHT` | `InvalidWeight` |
| 27 | `CHIFF_ERROR_INVALID_EVENT` | `InvalidEvent` |
| 30 | `CHIFF_ERROR_INVALID_TEMPO_FACTOR` | `InvalidTempoFactor` |
| 32 | `CHIFF_ERROR_INVALID_AUDIO` | `InvalidAudio` |
| 33 | `CHIFF_ERROR_INVALID_EMPHASIS` | [`InvalidEmphasis`](errors.md#invalidemphasis) |
| 34 | `CHIFF_ERROR_INVALID_TUNE` | [`TuneError`](errors.md#errors-of-a-tune) of `chiff::arrange` |
| 35 | `CHIFF_ERROR_INVALID_MIDI` | no [MIDI file](#midi-files) of format 0 or 1, or a broken one |
| 36 | `CHIFF_ERROR_INVALID_HAND` | [`HandError`](errors.md#errors-of-a-hand) of `chiff::arrange` |
| 37 | `CHIFF_ERROR_INVALID_PAN` | [`InvalidPan`](errors.md#errors-of-the-timeline) |
| 38 | `CHIFF_ERROR_INVALID_STEREO` | [`InvalidStereo`](errors.md#errors-of-the-timeline) |

28, 29 and 31 are not used.

## Sessions and tracks

[Tracks](tracks.md) through C: a session, and the tracks of [a
timeline](#the-timeline).

- `int chiff_session_new(const char *json, const ChiffData *data,
  ChiffSession **out)`: the session `json` describes, with `data`
  (`NULL` or `chiff_organ_data()`). Its A4 and its tuning are checked
  when a track is added; a Scala text is read here
  (`CHIFF_ERROR_INVALID_TUNING`). On failure `out` holds `NULL`.
- `void chiff_session_free(ChiffSession *session)`: frees it; nothing for
  `NULL`. The tracks added under it stay.

A session is immutable: calls with it may run on any threads at once; a
free must not race one.

Every call that takes a track takes a `place` too, `NULL` or a
`ChiffErrorPlace`. On failure it holds the error's `track`, 0 for the one of
the call, and `event` (the index in its `events` the error's `at` names),
`SIZE_MAX` where not known (both for malformed JSON); on success both are
`SIZE_MAX`.

The JSON of a session and a track, and what chiff can add to one, is in
[JSON](dev/json.md#sessions-and-tracks); what they mean is in [tracks](tracks.md).
A track on the voice is one singer, `"single"` or `"melody"`, notes only.

### Example

A track rendered and mixed. `json` is the track, such as
[this melody with a left hand](dev/json.md#sessions-and-tracks):

```c
ChiffSession *session;
ChiffTimeline *timeline;
ChiffErrorPlace place;

if (chiff_session_new("{\"sample_rate\": 48000}", NULL, &session) != CHIFF_OK
    || chiff_timeline_new(48000, false, &timeline) != CHIFF_OK
    || chiff_timeline_add_track(timeline, session, json, NULL, 0, 0.0, 0.0,
                                &place)
           != CHIFF_OK) {
    char message[256];
    chiff_last_error(message, sizeof message); /* place.event: which event */
    return fail(message);
}

bool rendered = true;
while (rendered) /* or on a thread of yours, while it plays */
    chiff_timeline_render_next(timeline, 0, &rendered);

ChiffMixer *mixer;
chiff_mixer_new(timeline, &mixer);
chiff_mixer_fill(mixer, out, frames); /* mono, from the start on */
```

The calls at the end return an error code too, left out here. Afterwards free
the mixer, the timeline and the session, each once.

For a left hand with a sound of its own, such as other stops of an organ, add
two tracks: the melody without `left_hand`, and the same melody again with the
other `instrument` and `"alone": true` in `improvised`. Its notes then sound
without the melody.

## Rubato

The timing a player adds ([rubato](arranging.md#rubato)), made from the track
with the melody and played by all that share its beat:

```c
chiff_rubato_new(melody, "{\"strength\": 0.5}", &rubato, &place);
chiff_timeline_add_track(timeline, session, melody, rubato, 0, 0.0, 0.0, &place);
chiff_timeline_add_track(timeline, session, beat, rubato, 0, 0.0, 0.0, &place);
played = chiff_rubato_at(rubato, written); /* for a cursor, in µs */
chiff_rubato_free(rubato); /* the tracks stay as they are */
```

- The style is the [JSON](dev/json.md#sessions-and-tracks) `rubato`, `RubatoStyle` in Rust:
  `"slow_ending": false` for a piece that is repeated, `melody_lead` for how
  much earlier the melody is struck than its chord.
- The track is read as `chiff_timeline_add_track` reads it, its left hand made up if it
  asks for that. One of no melody gives a rubato that moves nothing.
- All times are those the tracks are written in, from their 0, before `at`:
  tracks in one rubato start at one `at`. Audio is not moved: add it at
  `chiff_rubato_at` of its time.

## The timeline

[The timeline](timeline.md) through C: tracks and finished audio on one time
axis, rendered while it plays and mixed block by block. Three
handles:

- `ChiffAudio`: finished audio, mono samples at their rate, copied once by
  `chiff_audio_new` and shared by all they sound in.
- `ChiffTimeline`: the piece. `chiff_timeline_new` takes its
  sample rate and whether its peaks go `unlimited`;
  `chiff_timeline_add_track` adds a track as JSON, rendered by
  `chiff_timeline_render_next`, `chiff_timeline_add_audio` audio, each at its
  start in µs, its gain in dB and its pan from -1 to 1. There is no handle for Rust's `Part`: these are given
  when adding, and one audio may be added many times.
  `int chiff_timeline_peak(const ChiffTimeline *timeline, float *peak)`
  puts the piece's [peak](timeline.md#the-peak) into `peak`, which it
  leaves as it is on failure.
  `int chiff_timeline_stereo(ChiffTimeline *timeline, double level_db,
  int64_t delay)` puts it in [stereo](timeline.md#stereo); chiff's own choice
  is 8.0 dB and 400 µs. `chiff_mixer_fill` then gives a left and a right sample
  in turns, its `len` and what it returns counting both, and
  `uint32_t chiff_mixer_channels(const ChiffMixer *mixer)` is 2.
- `ChiffMixer`: a play head, of what the timeline held when
  `chiff_mixer_new` made it.

```c
chiff_timeline_new(48000, false, &timeline);
chiff_timeline_add_track(timeline, session, track, NULL, 0, 0.0, 0.0, NULL);
chiff_timeline_add_audio(timeline, cajon, 500000, -3.0, 0.0);
chiff_mixer_new(timeline, &mixer);

/* on a thread of its own, or several */
do {
    code = chiff_timeline_render_next(timeline, playing_from, &more);
} while (code == CHIFF_OK && more);

/* in the audio callback, once chiff_timeline_ready is far enough */
chiff_mixer_fill(mixer, buf, frames);
```

`chiff_timeline_sharing`, `chiff_timeline_held`, `chiff_timeline_estimate`
and `chiff_timeline_measure` are Rust's `Timeline::sharing`, `held`
([where a repeat starts](timeline.md#parts)), `estimate` and `measure`
([how loud a piece is](timeline.md#how-loud-a-piece-is)).

- **Freeing**: each handle once, by its `_free`, in any order: a timeline
  keeps the tracks and the samples of the audio added to it, a mixer those
  of its timeline.
- **Threads**: audio is immutable. While something is added to a timeline
  no other call on it may run; its other calls may run on any threads at
  once, `chiff_timeline_render_next` too. A mixer takes one call at a
  time, on any thread.
- **In an audio callback**: `chiff_mixer_fill` and `chiff_mixer_seek`
  neither allocate nor lock, and leave the last error as it is. Making and
  freeing a mixer does not belong there.
- **Errors**: the functions returning a code set the calling thread's last
  error; the others cannot fail, and take `NULL` for nothing. On failure
  a timeline is as it was.

## The arrangement

Notes written for a track by [`chiff::arrange`](arranging.md),
returned as events, without a session or a sound: to show them, to
change them, or to play them as a part of their own.

- `int chiff_arrange_left_hand(const char *json, const char *left_hand,
  char **out, ChiffErrorPlace *place)`: writes a left hand under the melody of
  the track `json`, read as `chiff_timeline_add_track` reads it, and puts its notes into
  `out`. `left_hand` is the JSON `left_hand` of
  [a track](dev/json.md#what-chiff-adds-to-a-track), with the same meaning; its `alone` changes
  nothing here, as the melody is never among the notes.
- `int chiff_arrange_right_hand(const char *json, const char *right_hand,
  char **out, ChiffErrorPlace *place)`: writes the notes that make the melody
  fuller, for the hand that plays it. `right_hand` is the JSON
  `right_hand` of a track.
- `int chiff_arrange_ornaments(const char *json, char **out,
  ChiffErrorPlace *place)`: puts [the ornaments](#ornaments-chosen) the track is
  played with into `out`.
- `int chiff_arrange_chords(const char *tune, char **out)`: finds
  [chords for a tune](#chords-for-a-tune).
- `int chiff_arrange_downbeat(const char *tune, int64_t *out)`: finds the first bar
  line of such a tune.
- `void chiff_arrange_free(char *notes)`: frees what one of them put into `out`;
  nothing for `NULL`.

For a hand `out` is a JSON array of `event`s, NUL-terminated, in order of start, then of
pitch, each a note on a key with its `start`, `length`, `gain_db` and `hand`,
`"lower"` or, of the right hand, `"upper"`. A note of the right hand also has the
`weight` and the `emphasis` of the melody's note above it, where that has them.
The notes of a rolled chord start one after another, as they are
played. Without a note or a chord in the bars the array is empty. On
failure, also on an instrument that has no such hand, `out` holds `NULL` and
`place` the event, as for `chiff_timeline_add_track`.

```c
char *notes;
if (chiff_arrange_left_hand(track,
        "{\"bars\": [0, 2000000, 4000000], \"beats\": 4, \"figure\": \"held\","
        " \"key\": {\"tonic\": 2, \"mode\": \"dorian\"},"
        " \"chords\": [[0, {\"root\": 2, \"kind\": \"minor\"}],"
        " [2000000, {\"root\": 0, \"kind\": \"major\"}]]}",
        &notes, &place) == CHIFF_OK) {
    /* [{"note":{"pitch":{"key":50},"start":0,"length":1000000,
     *           "gain_db":0.0,"hand":"lower"}}, ...] */
    chiff_arrange_free(notes);
}
```

To play both hands as one track, append the events to its `events` and make its
`style` `{"harmony": {"lead": "highest"}}`: it then sounds as a track with this
`left_hand`.

For both, the right hand comes first: append its notes in the same way, then
write the left hand for that track. It sounds as a track with this `right_hand` and
this `left_hand`.

### Ornaments chosen

`chiff_arrange_ornaments` returns what `"ornaments"` of a track come to, those it
improvises or gives, as a JSON array of `[event, ornament]` in the order of the
events, [the shape `{"given": ...}` takes](dev/json.md#ornaments-chosen).

A track with these `given`, and the same `scale`, plays as one that improvises
them. `event` counts the track's `events` from 0. If the track asks for a
`right_hand`, a `left_hand` or `split_hands`, it counts them as `given` does,
after these are made up.

A harp chooses its ornaments over the whole tune it is given
([ornaments](arranging.md#ornaments)). A caller that plays a song in parts, as one
track for each phrase, can have them chosen for the whole song, then give each
part its own, with the part's first event as 0. Give each part the `scale` too, as
a few notes hardly tell it. A chord rolled on the first note of a track has no
time before it, so that note comes up to 66 ms late; for a part that starts
later, start its track that much before its first note.

### Chords for a tune

`chiff_arrange_chords` finds [chords](arranging.md#chords-for-a-tune) in a key the
caller knows. The [tune and the chords](dev/json.md#chords-for-a-tune) are JSON, in
ticks of the score rather than µs. A tune that is not as it should be, as with notes
that overlap, is refused with `CHIFF_ERROR_INVALID_TUNE`.

`chiff_arrange_downbeat` puts into `out` the tick of the tune's first bar line, 0
or where an upbeat ends, for its `downbeat` where that is not known. It reads the
same tune, without its `key` and its `downbeat`; for chant it is 0. On failure
`out` holds 0.

## MIDI files

The parts of a MIDI file as tracks, by
[`chiff-midi`](../crates/chiff-midi/README.md), which says what of a file is
heard. It needs no session and plays nothing.

- `int chiff_midi_read(const uint8_t *bytes, size_t len, const char *choices,
  char **out)`: reads the `len` bytes of a file and puts what is in it into
  `out`. `choices` is `NULL` or [JSON](dev/json.md#midi-files). On failure `out` holds `NULL`:
  `CHIFF_ERROR_INVALID_MIDI` for what is no MIDI file or a broken one,
  `CHIFF_ERROR_BAD_JSON` for the choices.
- `void chiff_midi_free(char *file)`: frees what it put into `out`; nothing for
  `NULL`.

[The JSON](dev/json.md#midi-files) holds the bars, the metres and the parts, each with
its `track` to change and to give to `chiff_timeline_add_track`. To choose
instruments, read the file, look at its parts, and read it again.
