# How swingtune works

## In plain words

A historian keeps a signal small by storing a reading only when it matters. Two settings decide what matters: a deadband (the exception deviation) and a compression deviation. swingtune measures how much each signal jitters on its own, then replays your raw readings through a model of that archive with 24 different settings. For every setting it counts the points kept and measures how far the stored line strays from the raw readings. It recommends the largest setting whose error is still acceptable.

## The exact steps

For each tag (column, or tag of a long file). The file is read by the shared reader of plantbench; readings that are not numbers are dropped for that tag and counted.

1. **Checks.** Times must strictly increase within the tag, else the tag is an error that names the reading. Fewer than 500 readings is an error ("too short to judge"). This is decided before anything else.
2. **Classification** (`st_classify`, `ml/`). Values within 1e-9 of the range are merged. A tag with one value is *constant*. A candidate grid step is the 10th-percentile gap between distinct values; the tag sits on a grid when at least 90 % of the gaps are whole multiples of it within 2 %, and then the step and the number of levels are reported. A tag with at most 12 distinct values, or on a grid of at most 64 levels, is *step/status*: the recommendation is zero deadband, store every change. Everything else is *analog*.
3. **Noise** (`st_noise_sigma`). Two estimates: the Haar one, MAD of `(x[2i+1]-x[2i])/sqrt(2)` times 1.4826, and the second-difference one, MAD of `x[i-1]-2x[i]+x[i+1]` times 1.4826/sqrt(6). MAD is taken about the median of the coefficients, so a steady slope counts as zero noise. If the larger estimate is more than twice the smaller, the noise is flagged as not white and the larger is used; otherwise the Haar estimate. A noiseless signal gives zero, which is a valid result.
4. **Noise floor** (`st_effective_sigma`). The larger of the estimate and `step/sqrt(12)` when the tag sits on a grid (the error of rounding to the grid).
5. **Grid of deviations** (`st_deviation_grid`). 24 values, log-spaced, from 0.25 to 30 times the floor. With a floor of zero: from 0.001 % to 5 % of the range. The *range* is the 1st to the 99th percentile (the full range when those coincide).
6. **Simulation** (`st_simulate`, with `core/`). For every deviation: an exception filter with deviation/2 (the first reading, then any reading that differs from the last reported one by at least that much, and the final reading), feeding a swinging-door compressor (`st_swingdoor_push_timeout`) with the compression timeout. The kept points are joined by straight lines; RMSE and the largest absolute error are taken against every raw reading.
7. **Target** (`st_recommend`). The largest deviation with RMSE no larger than `noise-factor` times the floor (not applied when the floor is zero) and worst error no larger than the hard limit: `--max-error`, else `--max-error-pct` of the range, else 5 % of the range (0.1 % when the floor is zero). If no deviation qualifies, the tag has *no setting meets the target*, no numbers are given, and the reason names the finest setting's error.

The verdict adds up the readings and kept points of all tags that have a setting; step tags count one point for the first reading and one per change.

## Swinging-door compression

From the last kept point the compressor holds two slope limits, the steepest and shallowest lines that stay within the deviation of every reading since. A new reading outside both limits closes the corridor: the last reading that fitted is kept and a new corridor starts there. Guarantee, checked by a property test on random walks, steps and spikes with irregular times: every raw point lies within the deviation of the line between the two kept points around it (for the compressor alone, ahead of the exception filter), the first and last points are always kept, and a timeout forces a point.

The timeout acts on the stream that the exception filter passes on. A gap between two passed readings longer than the timeout keeps both ends.

## Parameters and defaults

| Parameter | Default |
| --- | --- |
| Deviations tried | 24, 0.25 to 30 noise floors |
| Noise factor | 1.0 (RMSE of at most one sigma) |
| Worst error limit | 5 % of range; 0.1 % with no measurable noise |
| Compression timeout | 3600 s (0 turns it off) |
| Fewest readings | 500 |
| Step tag | at most 12 values, or a grid of at most 64 levels |
| Exception deviation | half the compression deviation |

## Limits

- The noise is measured, not known. Slow drifting noise defeats both estimators; the tool flags it when they disagree but cannot fix it. A signal that moves quickly compared with its noise can make the Haar estimate too large.
- With a deadband in front, a flat stretch followed by a jump is stored as one line between two points, as in a real historian; the error shows in the worst-error figure.
- The recommendation is the largest grid value that meets the target, so it can be up to one grid step (about 23 %) below the exact limit. For white noise the swinging door at twice the noise leaves an RMSE just under one sigma, which is why recommendations for white-noise tags land near 2 sigma.
- Timestamps are taken as the reader gives them (no zone shift); only the differences matter.

## References

- E. H. Bristol, "Swinging door trending: adaptive trend recording?", ISA National Conference Proceedings, 1990.
- D. L. Donoho and I. M. Johnstone, "Ideal spatial adaptation by wavelet shrinkage", Biometrika 81 (1994): the median absolute deviation of the finest wavelet coefficients as a noise estimate.
