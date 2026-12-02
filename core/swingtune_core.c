/* swungtune_core.c — implementation of the streaming compression kernels.
 *
 * Yunus Emre Vurgun & Fable 5.2 — MIT licence.
 */
#include "swingtune_core.h"

#include <math.h>

void st_exception_init(st_exception_filter *filter, double exception)
{
    if (filter == 0) {
        return;
    }
    filter->exception = exception > 0.0 ? exception : 0.0;
    filter->has_reported = 0;
    filter->reported.t = 0.0;
    filter->reported.y = 0.0;
    filter->has_last = 0;
    filter->last.t = 0.0;
    filter->last.y = 0.0;
}

int st_exception_push(st_exception_filter *filter, double t, double y,
                      st_sample *out)
{
    if (filter == 0 || out == 0) {
        return -1;
    }
    filter->last.t = t;
    filter->last.y = y;
    filter->has_last = 1;

    if (!filter->has_reported ||
        fabs(y - filter->reported.y) >= filter->exception) {
        filter->reported.t = t;
        filter->reported.y = y;
        filter->has_reported = 1;
        out->t = t;
        out->y = y;
        return 1;
    }
    return 0;
}

int st_exception_flush(st_exception_filter *filter, st_sample *out)
{
    if (filter == 0 || out == 0) {
        return -1;
    }
    if (!filter->has_last) {
        return 0;
    }
    if (filter->has_reported && filter->reported.t == filter->last.t &&
        filter->reported.y == filter->last.y) {
        return 0;
    }
    *out = filter->last;
    filter->reported = filter->last;
    filter->has_reported = 1;
    return 1;
}

void st_swingdoor_init(st_swingdoor *door, double deviation)
{
    if (door == 0) {
        return;
    }
    door->deviation = deviation > 0.0 ? deviation : 0.0;
    door->has_start = 0;
    door->start.t = 0.0;
    door->start.y = 0.0;
    door->has_best = 0;
    door->best.t = 0.0;
    door->best.y = 0.0;
    door->lower = -INFINITY;
    door->upper = INFINITY;
}

/* Corridor bounds for a raw sample that must lie within `deviation` of a
 * line through the start sample. The caller guarantees t > start.t. */
static void extend_corridor(st_swingdoor *door, double t, double y)
{
    double dt = t - door->start.t;
    double lower = (y - door->deviation - door->start.y) / dt;
    double upper = (y + door->deviation - door->start.y) / dt;

    if (lower > door->lower) {
        door->lower = lower;
    }
    if (upper < door->upper) {
        door->upper = upper;
    }
}

int st_swingdoor_push_timeout(st_swingdoor *door, double t, double y,
                              double max_interval, st_sample *out)
{
    double slope;
    int fits;

    if (door == 0 || out == 0) {
        return -1;
    }
    /* Non-finite values and timestamps that do not advance are rejected
     * before any state changes, so a rejected push leaves the door as it was. */
    if (!isfinite(t) || !isfinite(y)) {
        return -1;
    }

    if (!door->has_start) {
        door->start.t = t;
        door->start.y = y;
        door->has_start = 1;
        door->best = door->start;
        door->has_best = 1;
        door->lower = -INFINITY;
        door->upper = INFINITY;
        *out = door->start;
        return 1;
    }

    if (t <= door->best.t) {
        return -1;
    }

    /* A kept segment may not span longer than max_interval (0 disables it):
     * past that span the sample closes the segment, which forces a kept point
     * even when the signal is straight. */
    fits = 1;
    if (max_interval > 0.0 && door->best.t > door->start.t &&
        t - door->start.t > max_interval) {
        fits = 0;
    }
    if (fits) {
        slope = (y - door->start.y) / (t - door->start.t);
        fits = door->lower <= slope && slope <= door->upper;
    }

    if (fits) {
        door->best.t = t;
        door->best.y = y;
        door->has_best = 1;
        extend_corridor(door, t, y);
        return 0;
    }

    /* The corridor broke: keep the last raw sample that still fitted, then
     * start a new segment at it. The current sample is alone in the new
     * segment, so it fits by definition. */
    *out = door->best;
    door->start = door->best;
    door->best.t = t;
    door->best.y = y;
    door->has_best = 1;
    door->lower = -INFINITY;
    door->upper = INFINITY;
    extend_corridor(door, t, y);
    return 1;
}

int st_swingdoor_push(st_swingdoor *door, double t, double y, st_sample *out)
{
    return st_swingdoor_push_timeout(door, t, y, 0.0, out);
}

int st_swingdoor_flush(st_swingdoor *door, st_sample *out)
{
    if (door == 0 || out == 0) {
        return -1;
    }
    if (!door->has_start || !door->has_best) {
        return 0;
    }
    if (door->best.t == door->start.t && door->best.y == door->start.y) {
        return 0;
    }
    *out = door->best;
    /* The corridor belonged to the old start; the next segment begins fresh. */
    door->start = door->best;
    door->lower = -INFINITY;
    door->upper = INFINITY;
    return 1;
}
