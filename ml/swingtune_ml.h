/* swungtune_ml.h — tag classification, noise estimation, compression
 * simulation and recommendation.
 *
 * Yunus Emre Vurgun & Fable 5.2 — MIT licence.
 *
 * C++17. This is the learner: it decides what kind of signal a tag carries,
 * estimates its noise, and simulates the core kernel over a grid of
 * compression deviations so the tool can recommend one. The streaming
 * compression itself lives in core/swingtune_core.h and allocates nothing.
 *
 * No exceptions cross this interface. Every function returns 0 on success and
 * a negative st_status on failure; a failed call writes nothing useful.
 */
#ifndef SWINGTUNE_ML_H
#define SWINGTUNE_ML_H

#include <stddef.h>

#ifdef __cplusplus
extern "C" {
#endif

#define ST_OK          0
#define ST_ERR_NULL  (-1)
#define ST_ERR_ARG   (-2)
#define ST_ERR_NODATA (-3)
#define ST_ERR_MEM   (-4)
#define ST_CONSTANT_SIGNAL 1

typedef enum st_tag_type {
    ST_TYPE_UNKNOWN = 0,
    ST_TYPE_CONSTANT = 1,
    ST_TYPE_DISCRETE = 2,
    ST_TYPE_ANALOG = 3
} st_tag_type;

typedef struct st_classification {
    int type;          /* st_tag_type */
    size_t distinct;   /* distinct values after merging near-equal samples */
    int has_grid;      /* 1 when the values sit on one regular grid */
    double grid_step;  /* spacing of that grid, engineering units */
    size_t levels;     /* number of grid levels across the observed range */
} st_classification;

typedef struct st_noise {
    int ok;                  /* 1 when a sigma was estimated */
    double sigma_haar;       /* finest-scale Haar detail estimate */
    double sigma_second;     /* second-difference estimate */
    double sigma;            /* selected sigma (the larger when they disagree) */
    int white;               /* 1 when the two estimators agree within 2x */
} st_noise;

typedef struct st_sim_point {
    double deviation;   /* compression deviation used for this run */
    size_t kept;        /* samples kept */
    double ratio;       /* raw samples / kept samples */
    double rmse;        /* root mean square error of the reconstruction */
    double max_error;   /* largest absolute reconstruction error */
} st_sim_point;

typedef struct st_recommendation {
    int found;          /* 1 when some deviation met the limits */
    size_t index;       /* index into the st_sim_point array */
    double deviation;   /* compression deviation of that run */
} st_recommendation;

/* Classifies a tag from its raw values. Non-finite values are skipped.
 * A tag with no finite sample yields ST_ERR_NODATA. */
int st_classify(const double *y, size_t n, st_classification *out);

/* Estimates noise from the finest Haar detail and a second difference, each
 * as the median absolute deviation about the median of its coefficients. A
 * noiseless signal (ramp, sine, sawtooth, constant) is a success: ok = 1 and
 * sigma = 0 when no coefficient varies beyond the median's spread.
 * Needs at least 8 finite samples; below that returns ST_ERR_NODATA with
 * out->ok = 0. */
int st_noise_sigma(const double *y, size_t n, st_noise *out);

/* Sigma the deviation grid is built from: the estimate, but never below the
 * quantisation floor step / sqrt(12) of a tag that sits on a grid. Zero means
 * no measurable noise; the caller then builds the grid from the tag's span.
 * Needs a successful estimate (noise->ok == 1), else ST_ERR_NODATA. */
int st_effective_sigma(const st_classification *cls, const st_noise *noise,
                       double *out_sigma);

/* Writes 24 logarithmically spaced deviations to caller-owned out[24].
 * A zero floor uses the span; a zero floor and span return
 * ST_CONSTANT_SIGNAL without writing a grid. */
int st_deviation_grid(double noise_floor, double span, double *out);

/* Simulates the deadband-plus-swinging-door archive for each deviation.
 * `deviations` must be positive and strictly increasing; `t` must be
 * strictly increasing. `max_interval` is the longest time the archive may go
 * without a kept point (the compression timeout, in the unit of t); 0
 * disables it. One st_sim_point is written per deviation. */
int st_simulate(const double *t, const double *y, size_t n,
                const double *deviations, size_t m, double max_interval,
                st_sim_point *out);

/* Picks the largest deviation whose run met both limits. A limit <= 0 is
 * ignored. `sims` must be ordered by increasing deviation. On success,
 * found = 0 means no deviation was chosen; index and deviation are invalid. */
int st_recommend(const st_sim_point *sims, size_t m,
                 double rmse_limit, double max_error_limit,
                 st_recommendation *out);

#ifdef __cplusplus
}
#endif

#endif /* SWINGTUNE_ML_H */
