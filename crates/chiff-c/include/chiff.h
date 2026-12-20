/*
 * chiff: C interface. In development; not a stable interface yet.
 * Written by hand from crates/chiff-c/src/lib.rs; keep the two in step.
 */
#ifndef CHIFF_H
#define CHIFF_H

#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

/* Measured data for the renderer. None exists yet: pass NULL. */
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
 * json is NUL-terminated UTF-8: the Sound of the Rust API as JSON, as
 * described in crates/chiff-c/src/request.rs (ARCHITECTURE.md, section 7).
 * The shape is not settled yet and may change.
 *
 * Returns 0 on success, with out holding the samples (pass it to
 * chiff_free once done); a sound of no samples is held as none
 * (samples NULL, len 0). Returns a non-zero value if json or out is
 * NULL, if data is not NULL (no data exists yet; it is not read), if the
 * request cannot be read or the sound cannot be rendered; out, where not
 * NULL, then holds no samples. What out held before is overwritten, not
 * freed.
 */
int chiff_render(const char *json, uint32_t sample_rate, const ChiffData *data,
                 ChiffSamples *out);

/*
 * Frees the samples chiff_render put into samples and sets it to hold
 * none. Does nothing if samples is NULL or holds none; then only its
 * samples field is read, so len may be left uninitialised.
 */
void chiff_free(ChiffSamples *samples);

#ifdef __cplusplus
}
#endif

#endif /* CHIFF_H */
