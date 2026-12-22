/*
 * chiff: C interface. In development: it may change until the first
 * release and is fixed from then on.
 * Written by hand from crates/chiff-c/src/lib.rs; keep the two in step.
 */
#ifndef CHIFF_H
#define CHIFF_H

#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

/*
 * Results of chiff_render. 0 is success; every other value names one kind
 * of failure. The numbers are fixed from the first release: a value keeps
 * its meaning, new kinds get new numbers. Unstable: 18 to 20, the voice's
 * (the voice is still being tuned), 21, the key's, and 22 to 30, level
 * 2's (sessions, tracks and plans); their numbers are reserved, but what
 * they refuse may change in any release.
 */
#define CHIFF_OK 0
/* json or out is NULL. */
#define CHIFF_ERROR_NULL_ARGUMENT 1
/* data is neither NULL nor chiff_organ_data(). */
#define CHIFF_ERROR_INVALID_DATA 2
/* json is not UTF-8. */
#define CHIFF_ERROR_INVALID_UTF8 3
/* json is not JSON, or not a request of the shape doc/c-interface.md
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
/* An organ drawing no stops. */
#define CHIFF_ERROR_INVALID_REGISTRATION 17
/* A voice's singer with a field outside the box the voice is tested
 * over. */
#define CHIFF_ERROR_INVALID_SINGER 18
/* A voice's vowel whose formants lie outside 50 Hz to 10 kHz or do not
 * rise as its singer sings them. */
#define CHIFF_ERROR_INVALID_VOWEL 19
/* A voice's approach_for below 0. */
#define CHIFF_ERROR_INVALID_APPROACH 20
/* A note's or a run's step's key outside 0 to 127. Unstable, as the key. */
#define CHIFF_ERROR_INVALID_KEY 21
/* A session's A4 outside 220 to 880 Hz. */
#define CHIFF_ERROR_INVALID_A4 22
/* A session's tuning: a Scala text not read, an offset not finite. */
#define CHIFF_ERROR_INVALID_TUNING 23
/* An event's start before 0. */
#define CHIFF_ERROR_INVALID_START 24
/* An event's or a track's gain_db not finite, or above 48 dB. */
#define CHIFF_ERROR_INVALID_GAIN 25
/* An event's weight not in 0 to 1. */
#define CHIFF_ERROR_INVALID_WEIGHT 26
/* An event the track's style does not take: a chord or an overlap in a
 * melody or a part, a second event of a single. */
#define CHIFF_ERROR_INVALID_EVENT 27
/* A track or a clip past the plans' count. */
#define CHIFF_ERROR_INVALID_INDEX 28
/* A buffer not of the clip's samples. */
#define CHIFF_ERROR_INVALID_BUFFER 29
/* A part's tempo_factor not finite, or not above 0. */
#define CHIFF_ERROR_INVALID_TEMPO_FACTOR 30

/* Measured data for the renderer: NULL, or chiff_organ_data(). */
typedef struct ChiffData ChiffData;

/* Samples rendered by chiff_render, owned by chiff until passed to
 * chiff_free. Holds none when samples is NULL, whatever len holds;
 * chiff sets len to 0 wherever it sets samples to NULL. */
typedef struct ChiffSamples {
    float *samples;
    size_t len;
} ChiffSamples;

/*
 * Renders the sound described by json at sample_rate into out.
 *
 * json is NUL-terminated UTF-8: the Sound of the Rust API as JSON, every
 * name in snake_case, unknown fields refused, in the shape
 * doc/c-interface.md ("The request") gives with its grammar and examples.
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
 * The revision of the model of the instrument named kind as in a request
 * ("flute", "plain_tone"): raised whenever its sound changes, so that
 * sounds a caller keeps can be keyed by it. 0 if kind is NULL or names no
 * instrument, and for the organ in a build without the organ feature.
 * kind is NUL-terminated. Leaves the last error as it is.
 */
uint32_t chiff_revision(const char *kind);

/*
 * Frees the samples chiff_render put into samples and sets it to hold
 * none. Does nothing if samples is NULL or holds none; then only its
 * samples field is read, so len may be left uninitialised.
 */
void chiff_free(ChiffSamples *samples);

/*
 * Level 2 (doc/c-interface.md, "Sessions and plans"): tracks planned
 * under a session into plans, their clips rendered from the plans and
 * mixed by the caller (doc/planner.md). Every function below but the
 * frees and chiff_plans_json sets the calling thread's last error.
 * Sessions and plans are immutable: any call on them may run on any
 * thread at once, but a free must not race a call on the same handle.
 */

/* A session: sample rate, A4, tuning and data, for planning. */
typedef struct ChiffSession ChiffSession;

/* The plans of one planning call, one per track. */
typedef struct ChiffPlans ChiffPlans;

/* Where a planning error lies; SIZE_MAX where not known. */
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

/* Frees a session; nothing for NULL. Plans made under it stay. */
void chiff_session_free(ChiffSession *session);

/*
 * Plans the track json describes under session into out: plans of that
 * one track, as chiff_plan_all plans a piece of it alone (an error's
 * track is 0). Pass out to chiff_plans_free once done. On failure out,
 * where not NULL, holds NULL, and place, where not NULL, the error's
 * track and event; on success place holds SIZE_MAX twice.
 */
int chiff_plan(const ChiffSession *session, const char *json,
               ChiffPlans **out, ChiffErrorPlace *place);

/* As chiff_plan, for json a JSON array of the tracks of one piece, one
 * plan per track in their order. */
int chiff_plan_all(const ChiffSession *session, const char *json,
                   ChiffPlans **out, ChiffErrorPlace *place);

/*
 * The plans as a JSON array, one per track, NUL-terminated UTF-8, owned
 * by plans until they are freed; NULL for NULL. Leaves the last error
 * as it is.
 */
const char *chiff_plans_json(const ChiffPlans *plans);

/*
 * Renders clip clip of track track of plans into buf, len floats the
 * caller owns, len exactly the clip's samples (buf may be NULL for 0).
 */
int chiff_render_clip(const ChiffPlans *plans, size_t track, size_t clip,
                      float *buf, size_t len);

/* Frees plans; nothing for NULL. */
void chiff_plans_free(ChiffPlans *plans);

#ifdef __cplusplus
}
#endif

#endif /* CHIFF_H */
