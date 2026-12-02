/* swungtune_ml.cpp — classification, noise estimation and simulation.
 *
 * Yunus Emre Vurgun & Fable 5.2 — MIT licence.
 */
#include "swingtune_ml.h"

#include "swingtune_core.h"

#include <algorithm>
#include <cmath>
#include <cstdint>
#include <limits>
#include <vector>

namespace {

constexpr double kMadScale = 1.4826; /* 1 / Phi^-1(0.75) */

/* Median of the values; the vector is reordered. */
double median_of(std::vector<double> &values)
{
    if (values.empty()) {
        return 0.0;
    }
    size_t middle = values.size() / 2;
    std::nth_element(values.begin(), values.begin() + middle, values.end());
    double high = values[middle];
    if (values.size() % 2 == 1) {
        return high;
    }
    double low = *std::max_element(values.begin(), values.begin() + middle);
    return 0.5 * (low + high);
}

/* Median absolute deviation about the median of the values. Centring matters:
 * a steady slope gives equal Haar coefficients, whose deviation is zero, while
 * the deviation about zero would report the slope as noise. */
double centred_mad(const std::vector<double> &values)
{
    std::vector<double> work = values;
    double centre = median_of(work);
    for (double &value : work) {
        value = std::fabs(value - centre);
    }
    return median_of(work);
}

std::vector<double> finite_values(const double *y, size_t n)
{
    std::vector<double> values;
    values.reserve(n);
    for (size_t i = 0; i < n; ++i) {
        if (std::isfinite(y[i])) {
            values.push_back(y[i]);
        }
    }
    return values;
}

/* Writes the classification of already-sorted finite values. */
st_classification classify_sorted(const std::vector<double> &values)
{
    st_classification result;
    result.type = ST_TYPE_ANALOG;
    result.distinct = 0;
    result.has_grid = 0;
    result.grid_step = 0.0;
    result.levels = 0;

    const double span = values.back() - values.front();
    if (!(span > 0.0)) {
        result.type = ST_TYPE_CONSTANT;
        result.distinct = 1;
        result.levels = 1;
        return result;
    }

    const double tolerance = span * 1e-9;
    std::vector<double> centres;
    centres.reserve(values.size());
    centres.push_back(values.front());
    for (double value : values) {
        if (value - centres.back() > tolerance) {
            centres.push_back(value);
        }
    }
    result.distinct = centres.size();

    /* A few off-grid readings must not obscure a regular quantisation step.
     * Use the tenth-percentile positive gap as a candidate and require at least 90% of
     * gaps to be whole multiples of it within two percent. */
    std::vector<double> gaps;
    gaps.reserve(centres.size() - 1);
    for (size_t i = 1; i < centres.size(); ++i) {
        gaps.push_back(centres[i] - centres[i - 1]);
    }
    std::vector<double> work = gaps;
    size_t candidate = work.size() / 10;
    std::nth_element(work.begin(), work.begin() + candidate, work.end());
    double step = work[candidate];
    if (std::isfinite(step) && step > 0.0) {
        size_t matching = 0;
        for (double gap : gaps) {
            double multiple = gap / step;
            if (multiple >= 0.5 &&
                std::fabs(multiple - std::round(multiple)) <= 0.02) {
                ++matching;
            }
        }
        double levels = span / step + 1.0;
        if (matching >= gaps.size() - gaps.size() / 10 &&
            std::isfinite(levels) && levels >= 2.0 &&
            levels < static_cast<double>(std::numeric_limits<size_t>::max())) {
            result.has_grid = 1;
            result.grid_step = step;
            result.levels = static_cast<size_t>(std::floor(levels + 0.5));
        }
    }

    result.type = result.distinct <= 12 ? ST_TYPE_DISCRETE : ST_TYPE_ANALOG;
    return result;
}

} /* namespace */

extern "C" int st_classify(const double *y, size_t n, st_classification *out)
{
    if (out == 0 || (y == 0 && n > 0)) {
        return ST_ERR_NULL;
    }
    try {
        std::vector<double> values = finite_values(y, n);
        if (values.empty()) {
            return ST_ERR_NODATA;
        }
        std::sort(values.begin(), values.end());
        *out = classify_sorted(values);
        return ST_OK;
    } catch (...) {
        return ST_ERR_MEM;
    }
}

extern "C" int st_noise_sigma(const double *y, size_t n, st_noise *out)
{
    if (out == 0 || (y == 0 && n > 0)) {
        return ST_ERR_NULL;
    }
    out->ok = 0;
    out->sigma_haar = 0.0;
    out->sigma_second = 0.0;
    out->sigma = 0.0;
    out->white = 0;
    try {
        std::vector<double> values = finite_values(y, n);
        if (values.size() < 8) {
            return ST_ERR_NODATA;
        }

        std::vector<double> haar;
        haar.reserve(values.size() / 2);
        for (size_t i = 0; i + 1 < values.size(); i += 2) {
            haar.push_back((values[i + 1] - values[i]) / std::sqrt(2.0));
        }
        std::vector<double> second;
        second.reserve(values.size() - 2);
        for (size_t i = 1; i + 1 < values.size(); ++i) {
            second.push_back(values[i - 1] - 2.0 * values[i] + values[i + 1]);
        }

        out->sigma_haar = centred_mad(haar) * kMadScale;
        out->sigma_second = centred_mad(second) / std::sqrt(6.0) * kMadScale;

        /* Both zero is a valid noiseless result: the estimators agree. */
        double smaller = std::min(out->sigma_haar, out->sigma_second);
        double larger = std::max(out->sigma_haar, out->sigma_second);
        if (larger <= 2.0 * smaller) {
            out->white = 1;
            out->sigma = out->sigma_haar;
        } else {
            out->white = 0;
            out->sigma = larger;
        }
        out->ok = 1;
        return ST_OK;
    } catch (...) {
        return ST_ERR_MEM;
    }
}

extern "C" int st_effective_sigma(const st_classification *cls,
                                   const st_noise *noise, double *out_sigma)
{
    if (cls == 0 || noise == 0 || out_sigma == 0) {
        return ST_ERR_NULL;
    }
    if (noise->ok == 0) {
        return ST_ERR_NODATA;
    }
    if (!(noise->sigma >= 0.0)) {
        return ST_ERR_ARG;
    }
    /* Uniform quantisation error has standard deviation step / sqrt(12). */
    double quantisation_floor =
        cls->has_grid && cls->grid_step > 0.0
            ? cls->grid_step / std::sqrt(12.0)
            : 0.0;
    *out_sigma = std::max(noise->sigma, quantisation_floor);
    return ST_OK;
}

namespace {

/* Root mean square and largest absolute error between the raw samples and
 * the straight-line reconstruction through the kept samples. Both time
 * vectors are increasing. */
void reconstruction_error(const double *t, const double *y, size_t n,
                          const std::vector<double> &kept_t,
                          const std::vector<double> &kept_y, double *rmse,
                          double *max_error)
{
    size_t segment = 0;
    double sum_squares = 0.0;
    double worst = 0.0;

    for (size_t i = 0; i < n; ++i) {
        while (segment + 1 < kept_t.size() &&
               kept_t[segment + 1] <= t[i]) {
            ++segment;
        }
        double approximation;
        if (segment + 1 >= kept_t.size()) {
            approximation = kept_y[segment];
        } else {
            double t0 = kept_t[segment];
            double t1 = kept_t[segment + 1];
            double y0 = kept_y[segment];
            double y1 = kept_y[segment + 1];
            approximation = t1 == t0
                                ? y1
                                : y0 + (y1 - y0) * (t[i] - t0) / (t1 - t0);
        }
        double error = y[i] - approximation;
        sum_squares += error * error;
        worst = std::max(worst, std::fabs(error));
    }

    *rmse = n > 0 ? std::sqrt(sum_squares / static_cast<double>(n)) : 0.0;
    *max_error = worst;
}

} /* namespace */

extern "C" int st_deviation_grid(double noise_floor, double span, double *out)
{
    if (!out) return ST_ERR_NULL;
    if (!std::isfinite(noise_floor) || !std::isfinite(span) ||
        noise_floor < 0.0 || span < 0.0) return ST_ERR_ARG;
    if (noise_floor == 0.0 && span == 0.0) return ST_CONSTANT_SIGNAL;
    const double low = noise_floor > 0.0 ? noise_floor * 0.25 : span * 0.00001;
    const double high = noise_floor > 0.0 ? noise_floor * 30.0 : span * 0.05;
    if (!(low > 0.0) || !std::isfinite(high) || !(high > low)) return ST_ERR_ARG;
    const double log_low = std::log(low);
    const double increment = (std::log(high) - log_low) / 23.0;
    double values[24];
    values[0] = low;
    for (int i = 1; i < 23; ++i) {
        values[i] = std::exp(log_low + increment * i);
        if (!(values[i] > values[i - 1]) || !(values[i] < high)) return ST_ERR_ARG;
    }
    values[23] = high;
    if (!(values[23] > values[22])) return ST_ERR_ARG;
    for (int i = 0; i < 24; ++i) out[i] = values[i];
    return ST_OK;
}

extern "C" int st_simulate(const double *t, const double *y, size_t n,
                           const double *deviations, size_t m,
                           double max_interval, st_sim_point *out)
{
    if (t == 0 || y == 0 || deviations == 0 || out == 0) {
        return ST_ERR_NULL;
    }
    if (n == 0 || m == 0) {
        return ST_ERR_NODATA;
    }
    if (!(max_interval >= 0.0) || !std::isfinite(max_interval)) {
        return ST_ERR_ARG;
    }
    for (size_t i = 0; i < m; ++i) {
        if (!(deviations[i] > 0.0) ||
            (i > 0 && !(deviations[i] > deviations[i - 1]))) {
            return ST_ERR_ARG;
        }
    }
    for (size_t i = 1; i < n; ++i) {
        if (!(t[i] >= t[i - 1])) {
            return ST_ERR_ARG;
        }
    }

    try {
        std::vector<double> kept_t;
        std::vector<double> kept_y;
        for (size_t g = 0; g < m; ++g) {
            const double deviation = deviations[g];
            st_exception_filter filter;
            st_swingdoor door;
            st_exception_init(&filter, deviation * 0.5);
            st_swingdoor_init(&door, deviation);
            kept_t.clear();
            kept_y.clear();
            kept_t.reserve(n / 2 + 1);
            kept_y.reserve(n / 2 + 1);

            for (size_t i = 0; i < n; ++i) {
                st_sample reported;
                int result = st_exception_push(&filter, t[i], y[i], &reported);
                if (result < 0) {
                    return ST_ERR_ARG;
                }
                if (result == 1) {
                    st_sample kept;
                    int stored = st_swingdoor_push_timeout(
                        &door, reported.t, reported.y, max_interval, &kept);
                    if (stored < 0) {
                        return ST_ERR_ARG;
                    }
                    if (stored == 1) {
                        kept_t.push_back(kept.t);
                        kept_y.push_back(kept.y);
                    }
                }
            }

            st_sample tail;
            if (st_exception_flush(&filter, &tail) == 1) {
                st_sample kept;
                if (st_swingdoor_push_timeout(&door, tail.t, tail.y, max_interval, &kept) == 1) {
                    kept_t.push_back(kept.t);
                    kept_y.push_back(kept.y);
                }
            }
            if (st_swingdoor_flush(&door, &tail) == 1) {
                kept_t.push_back(tail.t);
                kept_y.push_back(tail.y);
            }

            st_sim_point &point = out[g];
            point.deviation = deviation;
            point.kept = kept_t.size();
            point.ratio = point.kept > 0
                              ? static_cast<double>(n) /
                                    static_cast<double>(point.kept)
                              : 0.0;
            reconstruction_error(t, y, n, kept_t, kept_y, &point.rmse,
                                 &point.max_error);
        }
        return ST_OK;
    } catch (...) {
        return ST_ERR_MEM;
    }
}

extern "C" int st_recommend(const st_sim_point *sims, size_t m,
                            double rmse_limit, double max_error_limit,
                            st_recommendation *out)
{
    if (sims == 0 || out == 0) {
        return ST_ERR_NULL;
    }
    out->found = 0;
    out->index = 0;
    out->deviation = 0.0;
    if (m == 0) {
        return ST_ERR_ARG;
    }
    for (size_t step = 0; step < m; ++step) {
        size_t index = m - 1 - step;
        const st_sim_point &point = sims[index];
        if (rmse_limit > 0.0 && !(point.rmse <= rmse_limit)) {
            continue;
        }
        if (max_error_limit > 0.0 &&
            !(point.max_error <= max_error_limit)) {
            continue;
        }
        out->found = 1;
        out->index = index;
        out->deviation = point.deviation;
        return ST_OK;
    }
    return ST_OK;
}
