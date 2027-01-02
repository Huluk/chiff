/*
 * chiff: C interface. In development: it may change until the first
 * release and is fixed from then on.
 * Written by hand from crates/chiff-c/src/lib.rs; keep the two in step.
 */
#ifndef CHIFF_H
#define CHIFF_H

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

/*
 * Results of chiff_render. 0 is success; every other value names one kind
 * of failure. The numbers are fixed from the first release: a value keeps
 * its meaning, new kinds get new numbers. Unstable: 18 to 20, the voice's
 * (the voice is still being tuned), 21, the key's, 22 to 32, level 2's
 * (sessions, tracks and timelines), 33, the emphasis's, 34, the tune's,
 * 35, MIDI's, 36, a hand's, and 37 to 39, a pan's, stereo's and a room's; their
 * numbers are reserved, but what they refuse may change
 * in any release.
 */
#define CHIFF_OK 0
/* json or out is NULL. */
#define CHIFF_ERROR_NULL_ARGUMENT 1
/* data is neither NULL nor chiff_organ_data(). */
#define CHIFF_ERROR_INVALID_DATA 2
/* json is not UTF-8. */
#define CHIFF_ERROR_INVALID_UTF8 3
/* json is not JSON, or not a request of the shape doc/dev/json.md
 * gives. */
#define CHIFF_ERROR_BAD_JSON 4
/* chiff panicked: a bug. */
#define CHIFF_ERROR_PANIC 5
/* The errors of the Rust API (chiff::Error), one per kind. */
#define CHIFF_ERROR_INVALID_SAMPLE_RATE 6
#define CHIFF_ERROR_INVALID_PITCH 7
#define CHIFF_ERROR_INVALID_LENGTH 8
#define CHIFF_ERROR_INVALID_ONSET 9
#define CHIFF_ERROR_ACCENT_OUT_OF_RANGE 10
#define CHIFF_ERROR_INVALID_SPREAD 11
#define CHIFF_ERROR_MISSING_DATA 12
#define CHIFF_ERROR_UNSUPPORTED 13
/* An error of a newer chiff that this interface has no code for yet. */
#define CHIFF_ERROR_OTHER 14
/* An accent's boost_db that is not finite, or above 48 dB. */
#define CHIFF_ERROR_INVALID_BOOST 15
/* A flute's or a voice's vibrato not in 0..=1 (NaN included). */
#define CHIFF_ERROR_INVALID_VIBRATO 16
/* An organ or a harpsichord drawing no stops. */
#define CHIFF_ERROR_INVALID_REGISTRATION 17
/* A voice's singer with a field outside the box the voice is tested
 * over. */
#define CHIFF_ERROR_INVALID_SINGER 18
/* A voice's vowel whose formants lie outside 50 Hz to 10 kHz or do not
 * rise as its singer sings them. */
#define CHIFF_ERROR_INVALID_VOWEL 19
/* A voice's approach_for below 0. */
#define CHIFF_ERROR_INVALID_APPROACH 20
/* A note's key outside 0 to 127. Unstable, as the key. */
#define CHIFF_ERROR_INVALID_KEY 21
/* A session's A4 outside 220 to 880 Hz. */
#define CHIFF_ERROR_INVALID_A4 22
/* A session's tuning: a Scala text not read, an offset not finite. */
#define CHIFF_ERROR_INVALID_TUNING 23
/* The start of an event, or of a track or audio on a timeline, before 0. */
#define CHIFF_ERROR_INVALID_START 24
/* The gain_db of an event or a track, or of a track or audio on a
 * timeline, not finite or above 48 dB. */
#define CHIFF_ERROR_INVALID_GAIN 25
/* An event's weight not in 0 to 1. */
#define CHIFF_ERROR_INVALID_WEIGHT 26
/* An event the track's style does not take: a chord or an overlap in a
 * melody, a second event of a single. */
#define CHIFF_ERROR_INVALID_EVENT 27
/* 28, 29 and 31 are not used. */

/* A harmony's tempo_factor not finite, or not above 0. */
#define CHIFF_ERROR_INVALID_TEMPO_FACTOR 30
/* Audio with a sample that is NaN or an infinity. */
#define CHIFF_ERROR_INVALID_AUDIO 32
/* The emphasis of a note not in -1 to 1, or a chord's not one per note. */
#define CHIFF_ERROR_INVALID_EMPHASIS 33
/* A tune to find chords for that is not in order, or too long. */
#define CHIFF_ERROR_INVALID_TUNE 34
/* Bytes that are no MIDI file of format 0 or 1, or a broken one. */
#define CHIFF_ERROR_INVALID_MIDI 35
/* A hand that cannot be written for a track: on another instrument, in bars
 * out of order, over a lower hand. */
#define CHIFF_ERROR_INVALID_HAND 36
/* A pan not in -1 to 1. */
#define CHIFF_ERROR_INVALID_PAN 37
/* A stereo's level not in 0 to 48 dB, or its delay not in 0 to 10 ms. */
#define CHIFF_ERROR_INVALID_STEREO 38
/* A room of no known kind, or its amount not in 0 to 1. */
#define CHIFF_ERROR_INVALID_ROOM 39
/* Notes of a harmony that one player cannot hold at once, as on a cello. */
#define CHIFF_ERROR_UNREACHABLE_CHORD 40

/* Measured data for the renderer: NULL, or chiff_organ_data(). */
typedef struct ChiffData ChiffData;

/* Samples rendered by chiff_render or chiff_render_track, owned by chiff
 * until passed to chiff_free. Holds none when samples is NULL, whatever len holds;
 * chiff sets len to 0 wherever it sets samples to NULL.
 *
 * held is the sample where the sound is let go, its length; its release
 * follows, up to len (doc/concepts.md, "A note's length"). In a
 * track it is where the last note ends; a release alone has 0, a hit len. A caller
 * with room for the length alone cuts the sound there, faded out over the
 * last 20 ms or so.
 *
 * lead_in is the sample where the time of a track starts: put that
 * one, not the first, at the time it is to start at, and its notes are heard on
 * time (doc/concepts.md, "When a note is heard"). 0 for a sound. */
typedef struct ChiffSamples {
    float *samples;
    size_t len;
    size_t held;
    size_t lead_in;
} ChiffSamples;

/*
 * Renders the sound described by json at sample_rate into out.
 *
 * json is NUL-terminated UTF-8: the Sound of the Rust API as JSON, every
 * name in snake_case, unknown fields refused, in the shape
 * doc/dev/json.md ("Sounds") gives with its grammar and examples.
 * Whether JSON stays is decided before chiff-c is published.
 *
 * Returns CHIFF_OK on success, with out holding the samples (pass it to
 * chiff_free once done); a sound of no samples is held as none
 * (samples NULL, len 0). Returns one of the CHIFF_ERROR_ codes above if
 * json or out is NULL, if data is neither NULL nor chiff_organ_data() (it
 * is not read), if the request cannot be read or the sound cannot be rendered;
 * out, where not NULL, then holds no samples. What out held before is
 * overwritten, not freed. Every call sets the calling thread's last
 * error message (see chiff_last_error): empty on success.
 */
int chiff_render(const char *json, uint32_t sample_rate, const ChiffData *data,
                 ChiffSamples *out);

/*
 * Copies the calling thread's last error message, UTF-8, into buf, a
 * buffer of cap bytes the caller owns: NUL-terminated, cut to at most
 * cap - 1 bytes at a character boundary. Writes nothing if buf is NULL
 * or cap is 0. Returns the message's whole length in bytes without the
 * NUL, so the message was cut if the result is cap or more: call with
 * NULL and 0 to learn the size to allocate (result + 1).
 * The message is empty if the thread's last chiff_render succeeded or
 * none ran. Its wording is for people and may change; the codes are the
 * contract.
 */
size_t chiff_last_error(char *buf, size_t cap);

/*
 * The organ's stops as data for chiff_render; NULL in a chiff built
 * without the organ (the cargo feature organ of chiff-c). Static: never
 * freed. Using it means crediting its sources and sharing the data under
 * CC BY-SA 4.0 (chiff-organ; see its CREDITS.md).
 */
const ChiffData *chiff_organ_data(void);

/*
 * Frees the samples chiff_render or chiff_render_track put into samples and
 * sets it to hold none. Does nothing if samples is NULL or holds none; then only its
 * samples field is read, so len may be left uninitialised.
 */
void chiff_free(ChiffSamples *samples);

/*
 * Sessions (doc/c-interface.md, "Sessions and tracks"): what the tracks of a
 * timeline share. A session is immutable: any calls with it may
 * run on any threads at once, but a free must not race one.
 */

/* A session: sample rate, A4, tuning and data. */
typedef struct ChiffSession ChiffSession;

/* Where an error in a track lies: the track, 0 for the one of a call, and
 * its event; SIZE_MAX where not known. */
typedef struct ChiffErrorPlace {
    size_t track;
    size_t event;
} ChiffErrorPlace;

/*
 * Makes the session json describes (NUL-terminated UTF-8), with data
 * (NULL or chiff_organ_data()), into out: pass it to chiff_session_free
 * once done. On failure out, where not NULL, holds NULL.
 */
int chiff_session_new(const char *json, const ChiffData *data,
                      ChiffSession **out);

/* Frees a session; nothing for NULL. Tracks added under it stay. */
void chiff_session_free(ChiffSession *session);

/*
 * Renders the track json describes (as chiff_timeline_add_track takes it)
 * alone, all of it at once, into out: what a timeline with nothing but it
 * gives, its peaks held to 0.89 too. The time 0 of the track is at lead_in of
 * the samples. Pass them to chiff_free once done. For a phrase to keep; a
 * piece of several tracks, or one that plays while it is rendered, needs a
 * timeline. On failure out, where not NULL, holds no samples, and *place,
 * where not NULL, tells where the error lies in the track, its track 0.
 */
int chiff_render_track(const ChiffSession *session, const char *json,
                       ChiffSamples *out, ChiffErrorPlace *place);

/*
 * The timeline (doc/c-interface.md, "The timeline"): tracks and finished
 * audio on one time axis, mixed block by block: mono, full scale at 1, held
 * to 0.89 (-1 dBFS) unless unlimited. What a handle was made of or given may
 * be freed before it, in any order.
 *
 * Tracks are rendered by chiff_timeline_render_next, on threads of the
 * caller's; the piece can be played meanwhile, from what is ready on.
 *
 * Audio is immutable, for any threads at once. While something is added to
 * a timeline no other call on it may run, its other calls may run on any
 * threads at once, and only one call at a time on a mixer. The functions
 * that return a code set the calling thread's last error; the others leave
 * it as it is.
 */

/* Finished audio: mono samples at their rate, held once and shared by all
 * they sound in. */
typedef struct ChiffAudio ChiffAudio;

/* A piece: tracks and audio, each at its start and gain. */
typedef struct ChiffTimeline ChiffTimeline;

/* A play head on a piece. */
typedef struct ChiffMixer ChiffMixer;

/* Where a player stretches time and makes up for it. */
typedef struct ChiffRubato ChiffRubato;

/*
 * Makes a rubato into out from the notes of the track json describes (as
 * chiff_timeline_add_track takes it), the one with the melody, played as
 * style says (JSON, doc/c-interface.md, "Rubato"; {"strength": 0.5} will do). Give it
 * to every track that shares its beat (chiff_timeline_add_track). A track
 * of no melody makes one that leaves every time as it is. Pass it to
 * chiff_rubato_free once done. On failure out, where not NULL, holds NULL,
 * and *place, where not NULL, tells where the error lies in the track.
 */
int chiff_rubato_new(const char *json, const char *style, ChiffRubato **out,
                     ChiffErrorPlace *place);

/* When what is written at time (microseconds) is played, for a cursor or
 * for audio; time itself for NULL. */
int64_t chiff_rubato_at(const ChiffRubato *rubato, int64_t time);

/* Frees a rubato; nothing for NULL. Tracks added in it stay. */
void chiff_rubato_free(ChiffRubato *rubato);

/*
 * Copies the len floats at samples (may be NULL for 0), mono at
 * sample_rate, into out: pass it to chiff_audio_free once done. A sample
 * that is NaN or an infinity is refused. On failure out, where not NULL,
 * holds NULL.
 */
int chiff_audio_new(const float *samples, size_t len, uint32_t sample_rate,
                    ChiffAudio **out);

/* Frees audio; nothing for NULL. What it was added to keeps it. */
void chiff_audio_free(ChiffAudio *audio);

/*
 * Makes an empty timeline at sample_rate into out: pass it to
 * chiff_timeline_free once done. Its peaks are held unless unlimited. On
 * failure out, where not NULL, holds NULL.
 */
int chiff_timeline_new(uint32_t sample_rate, bool unlimited,
                       ChiffTimeline **out);

/*
 * Puts the timeline in stereo: a part panned wholly to one side
 * (chiff_timeline_add_track, chiff_timeline_add_audio) is quieter by
 * level_db (0 to 48) and later by delay (microseconds, 0 to 10000) on the
 * other, and one between by less. chiff's own choice is 8.0 and 400; a delay
 * of 0 keeps the colour of the sound where both sides are added into one
 * again. A mixer made from then on gives a left and a right sample in turns;
 * lengths and places in the piece stay in samples of one side. On failure
 * the timeline is as it was.
 */
int chiff_timeline_stereo(ChiffTimeline *timeline, double level_db,
                          int64_t delay);

/*
 * Puts the timeline in a room: "small", a small room without furniture,
 * "hall", a concert hall, or "church", a wooden church; NULL for none, as it
 * is at first. amount (0 to 1) is how much of the room is heard, 1 as from a
 * seat in it, 0 nothing. The piece rings on after its last
 * sound: chiff_timeline_samples counts that in, chiff_timeline_held does not.
 * Heard by mixers made from then on. It takes some 10 ms. On failure the
 * timeline is as it was.
 */
int chiff_timeline_room(ChiffTimeline *timeline, const char *kind,
                        double amount);

/*
 * Makes an empty timeline into out, at the rate of other and unlimited or
 * not, in stereo or not and in its room if any, as it is: tracks added to it take the sounds they have in common
 * with those of other from there, rendered or not. For a piece built anew
 * with little changed: a track muted or at another gain, other bars. Pass
 * it to chiff_timeline_free once done. On failure out, where not NULL,
 * holds NULL.
 */
int chiff_timeline_sharing(const ChiffTimeline *other, ChiffTimeline **out);

/*
 * Adds the track json describes (NUL-terminated UTF-8,
 * doc/dev/json.md, "Sessions and tracks"), its 0 at at
 * (microseconds, not below 0), louder by gain_db (at most 48), played in
 * rubato where not NULL. pan, heard in stereo alone, goes from -1, left,
 * over 0, the middle, to 1, right. It is tuned by session, at the timeline's
 * rate, and not rendered yet. On failure the timeline is as it was, and
 * *place, where not NULL, tells where the error lies in the track, its
 * track 0.
 */
int chiff_timeline_add_track(ChiffTimeline *timeline,
                             const ChiffSession *session, const char *json,
                             const ChiffRubato *rubato, int64_t at,
                             double gain_db, double pan, ChiffErrorPlace *place);

/*
 * Renders one sound of the added tracks: of those not rendered nor being
 * rendered on another thread, the one needed first when playing from
 * sample from on. *rendered tells whether there was one: where not, all
 * that sounds from there on is rendered or, on other threads, about to be.
 * To be called in a loop, on one thread or several, never in an audio
 * callback: a sound takes some milliseconds.
 */
int chiff_timeline_render_next(const ChiffTimeline *timeline, uint64_t from,
                               bool *rendered);

/* The sample up to which a mixer that starts at from can be read now
 * without stopping short, at most chiff_timeline_samples; from where it
 * cannot start yet; 0 for NULL. */
uint64_t chiff_timeline_ready(const ChiffTimeline *timeline, uint64_t from);

/*
 * About how loud the piece's loudest 400 ms are, in LUFS, rendered or not:
 * within about 2 dB, from the notes of all its tracks at once, finished
 * audio as it is. Negative infinity for silence and for NULL. Not in an
 * audio callback.
 */
double chiff_timeline_estimate(const ChiffTimeline *timeline);

/*
 * Gives the loudness of the piece's loudest 400 ms in LUFS (ITU-R
 * BS.1770) and its peak in dB, 0 at full scale, both negative infinity
 * for silence; either may be NULL. Returns false, and gives neither,
 * before all of it is rendered and for NULL. It mixes the whole piece: not
 * in an audio callback. Before it is rendered chiff_timeline_estimate
 * tells about how loud it is.
 */
bool chiff_timeline_measure(const ChiffTimeline *timeline, double *loudest,
                            double *peak);

/* Adds audio, at the timeline's rate, whole, from at (microseconds, not
 * below 0) on, louder by gain_db (at most 48), at pan as a track. On failure the timeline is as
 * it was. */
int chiff_timeline_add_audio(ChiffTimeline *timeline, const ChiffAudio *audio,
                             int64_t at, double gain_db, double pan);

/* Samples from the first to the end of what ends last; 0 for NULL. */
uint64_t chiff_timeline_samples(const ChiffTimeline *timeline);

/* Samples from the first to where the last note is let go, or audio ends if
 * that is later: 0:00 of a repeat of the piece falls there, as past it only
 * releases sound. 0 for NULL. */
uint64_t chiff_timeline_held(const ChiffTimeline *timeline);

/* The sample that 0:00 falls on, 0 for NULL: a mixer starts this much sooner,
 * so that the first notes are heard on time. A caller that plays something
 * else along, a click or a picture, starts it this many samples after the
 * mixer. It can grow as tracks are added. */
uint64_t chiff_timeline_lead_in(const ChiffTimeline *timeline);

/* The sample that the time at (microseconds) falls on, to seek to, the lead-in
 * counted; 0 for a time before the first sample and for NULL. */
uint64_t chiff_timeline_sample_at(const ChiffTimeline *timeline, int64_t at);

/*
 * Puts the largest absolute sample a mixer of timeline gives, from 0 to
 * its end, into peak: 0 for an empty timeline, and above 1 where an
 * unlimited one goes there. Mixes the whole piece, block by block, in the
 * calling thread, but only up to the first sound not rendered yet
 * (chiff_timeline_ready). On failure peak is left as it is.
 */
int chiff_timeline_peak(const ChiffTimeline *timeline, float *peak);

/* Frees a timeline; nothing for NULL. Its mixers stay. */
void chiff_timeline_free(ChiffTimeline *timeline);

/*
 * Makes a mixer at the start of timeline into out, of what the timeline
 * holds now: pass it to chiff_mixer_free once done. On failure out, where
 * not NULL, holds NULL.
 */
int chiff_mixer_new(const ChiffTimeline *timeline, ChiffMixer **out);

/*
 * Fills buf with the next len samples and goes on after them. Returns how
 * many were the piece's: past its end, and from a sound not rendered yet
 * on, buf is silence; the next fill goes on where the piece stopped. The
 * end is where position is chiff_mixer_samples. Only silence and 0
 * for a NULL mixer; 0 and nothing done for a NULL buf. In stereo buf takes a
 * left and a right sample in turns, the left first: len counts both, as does
 * what is returned, and should be even. Neither this nor
 * chiff_mixer_seek allocates or locks, so an audio callback may call them.
 */
size_t chiff_mixer_fill(ChiffMixer *mixer, float *buf, size_t len);

/* Goes to sample sample; the next fill of a limited piece also mixes the
 * 0.2 s before it, and in a room what still rings there, some 1.5 to 3.5 s.
 * Nothing for NULL. */
void chiff_mixer_seek(ChiffMixer *mixer, uint64_t sample);

/* The sample the next fill starts with; 0 for NULL. */
uint64_t chiff_mixer_position(const ChiffMixer *mixer);

/* The timeline's samples when the mixer was made; 0 for NULL. */
uint64_t chiff_mixer_samples(const ChiffMixer *mixer);

/* 1, or 2 for a timeline in stereo; 0 for NULL. */
uint32_t chiff_mixer_channels(const ChiffMixer *mixer);

/* The timeline's sample rate; 0 for NULL. */
uint32_t chiff_mixer_sample_rate(const ChiffMixer *mixer);

/* Frees a mixer; nothing for NULL. Not in an audio callback. */
void chiff_mixer_free(ChiffMixer *mixer);

/*
 * The arrangement (doc/c-interface.md, "The arrangement"): notes written for a
 * track, to add to one, its ornaments, chords and a guitar's strums for a tune, and the
 * keys to play chords on.
 * They need nothing of the above: no session or sound.
 */

/*
 * Writes a left hand under the melody of the track json describes (as
 * chiff_timeline_add_track takes it), in the bars, the figure, the key and the chords
 * left_hand gives, JSON too, and puts its notes into out: a JSON array of
 * events as a track has them, NUL-terminated UTF-8, in order of start, then
 * of pitch; [] without a note or a chord in the bars. The melody is not among
 * them. Without chords they are found for the melody, in the key.
 * Pass out to chiff_arrange_free once done. On failure out, where not NULL,
 * holds NULL, and *place, where not NULL, tells where the error lies in the
 * track, its track 0; on success place holds SIZE_MAX twice.
 */
int chiff_arrange_left_hand(const char *json, const char *left_hand, char **out,
                          ChiffErrorPlace *place);

/*
 * Writes notes under many of the melody's, for the hand that plays it, so
 * that it sounds fuller, on the piano, the harpsichord, the organ and the harp:
 * the voice that the figure names, or on a piano without one as many as the
 * amount, in the bars, the key and the chords right_hand gives, JSON too. The
 * rest is as for chiff_arrange_left_hand. To write a left hand as well, write
 * it after these are added to the track.
 */
int chiff_arrange_right_hand(const char *json, const char *right_hand,
                           char **out, ChiffErrorPlace *place);

/*
 * Writes the notes with which a guitar accompanies its own tune, that of the
 * track json describes: a bass and broken chords, where one hand can hold them,
 * in the bars, the key and the chords fingerstyle gives, JSON too. The rest is
 * as for chiff_arrange_left_hand. Refused on every other instrument.
 */
int chiff_arrange_fingerstyle(const char *json, const char *fingerstyle,
                            char **out, ChiffErrorPlace *place);

/*
 * Puts into out the ornaments the track json describes is played with, those
 * its "ornaments" improvise or give: a JSON array of [event, ornament],
 * NUL-terminated UTF-8, as {"given": ...} takes them, each event counted from 0
 * as for an error's; [] without any. The rest is as for chiff_arrange_left_hand.
 */
int chiff_arrange_ornaments(const char *json, char **out,
                          ChiffErrorPlace *place);

/*
 * Finds chords to accompany the tune described, JSON with its key, its notes
 * and its metre in ticks, and puts them into out: a JSON array of
 * [tick, chord], NUL-terminated UTF-8, each chord until the next one's tick; []
 * for a tune without notes. Pass out to chiff_arrange_free once done. On failure
 * out, where not NULL, holds NULL.
 */
int chiff_arrange_chords(const char *tune, char **out);

/*
 * Guesses the key of the tune described, as for chiff_arrange_chords but without
 * its key and, if known, with its key signature, and puts it into out: JSON as
 * the tune's key takes it, NUL-terminated UTF-8, major, minor or dorian; null for
 * a tune without notes. Pass out to chiff_arrange_free once done. On failure out,
 * where not NULL, holds NULL.
 */
int chiff_arrange_key(const char *tune, char **out);

/*
 * Finds the keys to play chords on, a JSON array of chords one after another, and puts
 * them into out: a JSON array, NUL-terminated UTF-8, with an array of MIDI keys for each
 * chord, from the lowest up. The root is the bass, the whole chord lies close above it,
 * near the one before; [] without any. Pass out to chiff_arrange_free once done. On
 * failure out, where not NULL, holds NULL.
 */
int chiff_arrange_voicings(const char *chords, char **out);

/*
 * Finds the first bar line of the tune described, as for chiff_arrange_chords
 * but without its key, and puts its tick into out: 0, or where an upbeat ends.
 * On failure out, where not NULL, holds 0.
 */
int chiff_arrange_downbeat(const char *tune, int64_t *out);

/*
 * Has a guitar strum the tune described, as for chiff_arrange_chords but
 * without its key, by the chords strumming gives, JSON too, and puts the strums
 * into out: a JSON array in order, NUL-terminated UTF-8, each with its keys, its
 * start and length in ticks, its direction and its gain_db; [] without notes or
 * chords. Pass out to chiff_arrange_free once done. On failure out, where not
 * NULL, holds NULL.
 */
int chiff_arrange_strums(const char *tune, const char *strumming, char **out);

/*
 * Puts the keys a guitar plays a chord with into out: a JSON array, rising,
 * NUL-terminated UTF-8. grip is JSON with the chord and, if it is not equal
 * temperament, the tuning. Pass out to chiff_arrange_free once done. On failure
 * out, where not NULL, holds NULL.
 */
int chiff_arrange_grip(const char *grip, char **out);

/* Frees what a chiff_arrange_ function put into its out; nothing for NULL. */
void chiff_arrange_free(char *notes);

/*
 * Reads the len bytes of a MIDI file (doc/c-interface.md, "MIDI files") and
 * puts it into out: a JSON object, NUL-terminated UTF-8, with its bars and its
 * parts, each with the track to give to chiff_timeline_add_track. choices is
 * NULL, or JSON with the instruments to play the parts by; without one a part
 * is played by the instrument the file names, and its track is null where
 * chiff has none such. Pass out to chiff_midi_free once done. On failure out,
 * where not NULL, holds NULL. It needs no session.
 */
int chiff_midi_read(const uint8_t *bytes, size_t len, const char *choices,
                    char **out);

/* Frees what chiff_midi_read put into its out; nothing for NULL. */
void chiff_midi_free(char *file);

#ifdef __cplusplus
}
#endif

#endif /* CHIFF_H */
