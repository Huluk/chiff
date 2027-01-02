# C interface

Call chiff from C, or from any language that can call C. Describe a sound or a track as
[JSON](dev/json.md) and get f32 samples back.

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

Build `crates/chiff-c` as a static or a dynamic library; the header is
`crates/chiff-c/include/chiff.h`, where every function is documented. The crate is not
published yet. The licences its libraries carry are in its
[README](../crates/chiff-c/README.md).

## Rules for every call

- **Errors**: a function that returns an `int` gives `CHIFF_OK` (0) or an
  [error code](#error-codes). `chiff_last_error` copies the message of this thread's last
  error. Its wording may change; the codes are what to rely on.
- **Strings** you pass are NUL-terminated UTF-8. chiff does not keep them after the call.
- **Handles** (`ChiffSession`, `ChiffRubato`, `ChiffAudio`, `ChiffTimeline`, `ChiffMixer`)
  are yours to free, each once by its `_free`, in any order. What was made with one stays
  whole when it is freed. Do not free one while another thread uses it. On failure the handle you asked for is `NULL`.
- **Freeing `NULL`** does nothing.
- **Measured data**: `data` is `NULL`, or `chiff_organ_data()` for the organ's stops. That
  gives `NULL` unless `chiff-c` is built with its feature `organ`. Using it means crediting
  the sources and sharing the data under CC BY-SA 4.0
  ([credits](../crates/chiff-organ/CREDITS.md)).

## One sound

| Function | Does |
|---|---|
| `chiff_render` | renders the sound that `json` describes into a `ChiffSamples` |
| `chiff_free` | frees its samples |
| `chiff_last_error` | copies the last message into your buffer and returns its whole length |

- `chiff_render` overwrites `out` without freeing what it held. Free it first.
- On failure, and for a sound without samples, `samples` is `NULL` and there is nothing to
  free.
- To learn how long a message is, call `chiff_last_error(NULL, 0)` and allocate one byte
  more. In a smaller buffer the message is cut at a character boundary.

## Sessions and tracks

A session holds the sample rate, A4 and the tuning for the [tracks](tracks.md) of a piece.
This renders and mixes one track. `json` is the track, such as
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

The calls at the end return an error code too, left out here. Afterwards free the mixer,
the timeline and the session.

- `chiff_session_new` reads the tuning's Scala text. The rest of the session is checked
  when you add a track.
- For one track alone there is a shorter way: `chiff_render_track(session, json, &samples,
  &place)` renders all of it into a `ChiffSamples`.
- Calls with one session may run on any threads at once.
- `ChiffErrorPlace` says where an error lies: `event` is the index in the track's `events`,
  `SIZE_MAX` where not known. You may pass `NULL` instead.
- A track on the voice is one singer, `"single"` or `"melody"`, and notes only.
- To give a left hand a sound of its own, such as other stops of an organ, add two tracks:
  the melody without `left_hand`, and the same melody with the other `instrument` and
  `"alone": true` in `improvised`.

## The timeline

[The timeline](timeline.md) puts tracks and finished audio on one time axis and mixes them
while they are rendered:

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

| Handle | Is |
|---|---|
| `ChiffTimeline` | the piece; `chiff_timeline_new` takes its rate and whether its peaks go [unlimited](timeline.md#the-mix) |
| `ChiffAudio` | finished audio, copied once and shared by all the places it sounds in |
| `ChiffMixer` | a play head on what the timeline held when it was made |

A part's start in µs, its gain in dB and its pan from −1 to 1 are given when you add it.
One audio may be added many times. The functions are named after those of Rust, so
`chiff_timeline_ready` is [`Timeline::ready`](timeline.md#rendering-while-it-plays).

- **Where 0:00 is**: `chiff_timeline_lead_in(timeline)` samples after the first
  ([why](timeline.md#where-000-is)). In a track rendered alone,
  `ChiffSamples.lead_in`.
- **Stereo**: `chiff_timeline_stereo(timeline, 8.0, 400)` is chiff's
  [usual one](timeline.md#stereo). `chiff_mixer_fill` then gives a left and a right sample
  in turns, and counts both.
- **A room**: `chiff_timeline_room(timeline, "church", 0.5)` puts the piece in a
  [room](timeline.md#a-room), `small`, `hall` or `church`; `NULL` takes it out again.
- **Threads**: while you add something to a timeline, no other call on it may run. All its
  other calls may run at once. A mixer takes one call at a time.
- **In an audio callback** call only `chiff_mixer_fill` and `chiff_mixer_seek`. They neither
  allocate nor lock.
- A call that fails leaves the timeline as it was.

## Rubato

Let the beat bend to the melody ([rubato](arranging.md#rubato)). Make a rubato from the
track with the melody and give it to every track that shares its beat:

```c
chiff_rubato_new(melody, "{\"strength\": 0.5}", &rubato, &place);
chiff_timeline_add_track(timeline, session, melody, rubato, 0, 0.0, 0.0, &place);
chiff_timeline_add_track(timeline, session, beat, rubato, 0, 0.0, 0.0, &place);
played = chiff_rubato_at(rubato, written); /* for a cursor, in µs */
chiff_rubato_free(rubato); /* the tracks stay as they are */
```

- The style is the [JSON](dev/json.md#sessions-and-tracks) `rubato`. Set `"slow_ending"` to
  `false` for a piece that is repeated.
- Tracks in one rubato must start at the same `at`. All its times count from their 0.
- Audio does not move with it. Add audio at `chiff_rubato_at` of its time.
- A track without a melody gives a rubato that changes nothing.

## The arrangement

Have chiff write notes for a tune ([arranging](arranging.md)) and get them back as JSON, to
show, change or play them. No session is needed.

| Function | Gives |
|---|---|
| `chiff_arrange_left_hand` | the notes of a left hand under the track's melody |
| `chiff_arrange_right_hand` | the notes that make the melody fuller, for the hand that plays it |
| `chiff_arrange_fingerstyle` | the notes with which a [guitar](arranging.md#fingerstyle-guitar) accompanies its own tune |
| `chiff_arrange_ornaments` | the [ornaments](#ornaments-chosen) the track is played with |
| `chiff_arrange_chords` | [chords for a tune](#chords-for-a-tune) |
| `chiff_arrange_key` | the [key of a tune](#chords-for-a-tune), guessed |
| `chiff_arrange_voicings` | the keys to play [chords](arranging.md#voicings) on ([JSON](dev/json.md#voicings)) |
| `chiff_arrange_strums` | a guitar's [strums](arranging.md#strums) for a tune ([JSON](dev/json.md#strums-for-a-tune)) |
| `chiff_arrange_grip` | the keys a guitar plays a chord with ([JSON](dev/json.md#strums-for-a-tune)) |
| `chiff_arrange_downbeat` | the tick of a tune's first bar line |

Free what all but the last put into `out` with `chiff_arrange_free`.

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

`left_hand`, `right_hand` and `fingerstyle` are written as [in a track](dev/json.md#what-chiff-adds-to-a-track).
The notes come as `event`s in order of start, then of pitch. A rolled chord's start one
after another. Without a note or a chord in the bars the array is empty.

To play both hands as one track, append the events to its `events` and make its `style`
`{"harmony": {"lead": "highest"}}`. If you want both hands written, append the right hand's
notes first, then ask for the left hand of that track.

### Ornaments chosen

`chiff_arrange_ornaments` returns an array of `[event, ornament]`,
[the shape `{"given": ...}` takes](dev/json.md#ornaments-chosen). A track with these
`given`, and the same `scale`, plays as one that improvises them. `event` counts the
track's `events` from 0, after any hands it asks for are made up.

A harp chooses its ornaments over the whole tune. If you play a song in parts, one track for
each phrase:

1. Have the ornaments chosen for the whole song.
2. Give each part its own, counting from the part's first event, and the `scale` too.
3. A chord rolled on a track's first note makes that note up to 66 ms late. Start a later
   part's track that much earlier.

### Chords for a tune

`chiff_arrange_chords` finds [chords](arranging.md#chords-for-a-tune) in a key you know. The
[tune and the chords](dev/json.md#chords-for-a-tune) are JSON, in ticks of the score, not µs.

If you do not know where the first bar starts, ask `chiff_arrange_downbeat` first. It reads
the same tune without `key` and `downbeat`, and gives 0, or where an upbeat ends.

If you do not know the key, ask `chiff_arrange_key`, before or after the downbeat. It reads
the same tune without `key`, and its `signature` if you know it, and gives
`{"tonic":2,"mode":"dorian"}`: the tune's `key`, to put in. [How it goes by a
signature](arranging.md#chords-for-a-tune) is the same as in Rust. For a tune without notes
it gives `null`.

## MIDI files

`chiff_midi_read` gives the parts of a MIDI file as tracks, with its bars and metres, as
[JSON](dev/json.md#midi-files). Free it with `chiff_midi_free`. What of a file is heard is in
[`chiff-midi`](../crates/chiff-midi/README.md).

Each part has a `track` to change and to give to `chiff_timeline_add_track`. To choose
instruments, read the file, look at its parts, and read it again with your `choices`.

## Error codes

A code keeps its meaning from the first release on, and new errors get new numbers. Until
0.1, what 18 to 38 refuse may still change.

| Code | Name | Meaning |
|---|---|---|
| 0 | `CHIFF_OK` | success |
| 1 | `CHIFF_ERROR_NULL_ARGUMENT` | `json`, `out` or another pointer a call needs is `NULL`: a handle, `samples`, `chiff_timeline_peak`'s `peak` |
| 2 | `CHIFF_ERROR_INVALID_DATA` | `data` is neither `NULL` nor `chiff_organ_data()` (it is not read) |
| 3 | `CHIFF_ERROR_INVALID_UTF8` | `json` is not UTF-8 |
| 4 | `CHIFF_ERROR_BAD_JSON` | not JSON, or not a request of the [shape described](dev/json.md) |
| 5 | `CHIFF_ERROR_PANIC` | chiff panicked: a bug |
| 6 | `CHIFF_ERROR_INVALID_SAMPLE_RATE` | [`InvalidSampleRate`](errors.md#errors-of-a-sound) |
| 7 | `CHIFF_ERROR_INVALID_PITCH` | [`InvalidPitch`](errors.md#errors-of-a-sound) |
| 8 | `CHIFF_ERROR_INVALID_LENGTH` | [`InvalidLength`](errors.md#errors-of-a-sound) |
| 9 | `CHIFF_ERROR_INVALID_ONSET` | [`InvalidOnset`](errors.md#errors-of-a-sound) |
| 10 | `CHIFF_ERROR_ACCENT_OUT_OF_RANGE` | [`AccentOutOfRange`](errors.md#errors-of-a-sound) |
| 11 | `CHIFF_ERROR_INVALID_SPREAD` | [`InvalidSpread`](errors.md#invalidspread) |
| 12 | `CHIFF_ERROR_MISSING_DATA` | [`MissingData`](errors.md#errors-of-a-sound) |
| 13 | `CHIFF_ERROR_UNSUPPORTED` | [`Unsupported`](errors.md#unsupported) |
| 14 | `CHIFF_ERROR_OTHER` | an error of a newer chiff that this interface has no code for |
| 15 | `CHIFF_ERROR_INVALID_BOOST` | [`InvalidBoost`](errors.md#errors-of-a-sound) |
| 16 | `CHIFF_ERROR_INVALID_VIBRATO` | [`InvalidVibrato`](errors.md#errors-of-a-sound) |
| 17 | `CHIFF_ERROR_INVALID_REGISTRATION` | [`InvalidRegistration`](errors.md#errors-of-a-sound) |
| 18 | `CHIFF_ERROR_INVALID_SINGER` | [`InvalidSinger`](errors.md#errors-of-a-sound) |
| 19 | `CHIFF_ERROR_INVALID_VOWEL` | [`InvalidVowel`](errors.md#invalidvowel) |
| 20 | `CHIFF_ERROR_INVALID_APPROACH` | [`InvalidApproach`](errors.md#errors-of-a-sound) |
| 21 | `CHIFF_ERROR_INVALID_KEY` | [`InvalidKey`](errors.md#errors-of-a-sound) |
| 22 | `CHIFF_ERROR_INVALID_A4` | [`InvalidA4`](errors.md#errors-of-a-track) |
| 23 | `CHIFF_ERROR_INVALID_TUNING` | [`InvalidTuning`](errors.md#errors-of-a-track) |
| 24 | `CHIFF_ERROR_INVALID_START` | [`InvalidStart`](errors.md#errors-of-a-track) |
| 25 | `CHIFF_ERROR_INVALID_GAIN` | [`InvalidGain`](errors.md#errors-of-a-track) |
| 26 | `CHIFF_ERROR_INVALID_WEIGHT` | [`InvalidWeight`](errors.md#errors-of-a-track) |
| 27 | `CHIFF_ERROR_INVALID_EVENT` | [`InvalidEvent`](errors.md#errors-of-a-track) |
| 30 | `CHIFF_ERROR_INVALID_TEMPO_FACTOR` | [`InvalidTempoFactor`](errors.md#errors-of-a-track) |
| 32 | `CHIFF_ERROR_INVALID_AUDIO` | [`InvalidAudio`](errors.md#errors-of-the-timeline) |
| 33 | `CHIFF_ERROR_INVALID_EMPHASIS` | [`InvalidEmphasis`](errors.md#errors-of-a-sound) |
| 34 | `CHIFF_ERROR_INVALID_TUNE` | [`TuneError`](errors.md#errors-of-a-tune) of `chiff::arrange` |
| 35 | `CHIFF_ERROR_INVALID_MIDI` | no [MIDI file](#midi-files) of format 0 or 1, or a broken one |
| 36 | `CHIFF_ERROR_INVALID_HAND` | [`HandError`](errors.md#errors-of-a-hand) of `chiff::arrange` |
| 37 | `CHIFF_ERROR_INVALID_PAN` | [`InvalidPan`](errors.md#errors-of-the-timeline) |
| 38 | `CHIFF_ERROR_INVALID_STEREO` | [`InvalidStereo`](errors.md#errors-of-the-timeline) |
| 39 | `CHIFF_ERROR_INVALID_ROOM` | [`InvalidRoom`](errors.md#errors-of-the-timeline), or a room of no known name |
| 40 | `CHIFF_ERROR_UNREACHABLE_CHORD` | [`UnreachableChord`](errors.md#unreachablechord) |

28, 29 and 31 are not used.
