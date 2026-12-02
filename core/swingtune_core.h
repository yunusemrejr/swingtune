/* swungtune_core.h — streaming deadband and swinging-door compression.
 *
 * Yunus Emre Vurgun & Fable 5.2 — MIT licence.
 *
 * Plain C99. No allocation, no globals, no threads. A gateway can run these
 * kernels on a stream of samples with one fixed-size state struct each.
 *
 * Time is a double in seconds (or any monotonically increasing unit); values
 * are engineering units. Counts are size_t. A function that returns int
 * returns 1 when it produced a sample and 0 when it did not; a negative value
 * means the arguments were invalid and nothing was written.
 */
#ifndef SWINGTUNE_CORE_H
#define SWINGTUNE_CORE_H

#include <stddef.h>

#ifdef __cplusplus
extern "C" {
#endif

typedef struct st_sample {
    double t;
    double y;
} st_sample;

/* ------------------------------------------------------------------------- */
/* Exception (deadband) filter                                                */
/* ------------------------------------------------------------------------- */
/* Reports the first sample, then a sample only when it differs from the last
 * reported value by at least `exception`. Flushing reports the final raw
 * sample so an archive always ends where the raw stream ended.               */
typedef struct st_exception_filter {
    double exception;
    int has_reported;
    st_sample reported;
    int has_last;
    st_sample last;
} st_exception_filter;

void st_exception_init(st_exception_filter *filter, double exception);

/* Returns 1 and writes the sample to *out when it is reported. */
int st_exception_push(st_exception_filter *filter, double t, double y,
                      st_sample *out);

/* Writes the final raw sample if it was not the last reported one. */
int st_exception_flush(st_exception_filter *filter, st_sample *out);

/* ------------------------------------------------------------------------- */
/* Swinging-door compressor                                                   */
/* ------------------------------------------------------------------------- */
/* Keeps a sample when the straight line through the kept samples would leave
 * some raw sample more than `deviation` away vertically. The first sample is
 * kept at once; the last sample of the stream is kept on flush.
 *
 * Guarantee (checked by the property test): for every pair of consecutive
 * kept samples, every raw sample between them is within `deviation` of the
 * line joining the two kept samples.
 *
 * Timeout: with a positive `max_interval`, a kept segment never spans more
 * than that much time, so a straight signal still keeps points. The one
 * exception is a single raw gap longer than `max_interval`, where the two
 * samples at its ends are both kept.
 *
 * Timestamps must strictly increase. A push that does not advance time, or
 * that carries a non-finite t or y, returns -1 and changes nothing.            */
typedef struct st_swingdoor {
    double deviation;
    int has_start;
    st_sample start;      /* last kept sample */
    st_sample best;       /* latest raw sample that fits the corridor */
    int has_best;
    double lower;         /* slope bounds of the corridor from start */
    double upper;
} st_swingdoor;

void st_swingdoor_init(st_swingdoor *door, double deviation);

/* Push with a maximum kept-segment interval in the same unit as t. A
 * non-positive max_interval disables the timeout. Pass the same interval
 * for all pushes of a stream. Returns the same statuses as st_swingdoor_push. */
int st_swingdoor_push_timeout(st_swingdoor *door, double t, double y,
                              double max_interval, st_sample *out);

/* Returns 1 and writes a kept sample to *out when one is closed off. The
 * first sample pushed is kept immediately. Returns -1 for a rejected push. */
int st_swingdoor_push(st_swingdoor *door, double t, double y, st_sample *out);

/* Keeps the final sample of the stream. */
int st_swingdoor_flush(st_swingdoor *door, st_sample *out);

#ifdef __cplusplus
}
#endif

#endif /* SWINGTUNE_CORE_H */
