/* compressor_test.h — seeded property test for the swinging-door compressor.
 *
 * Yunus Emre Vurgun & Fable 5.2 — MIT licence.
 *
 * Include from a test translation unit that links core/swingtune_core.c, then
 * call run_compressor_property_tests(). It returns the number of failed checks
 * and prints one line per failure to stderr.
 */
#ifndef SWINGTUNE_COMPRESSOR_TEST_H
#define SWINGTUNE_COMPRESSOR_TEST_H

#include "swingtune_core.h"

#include <cmath>
#include <cstddef>
#include <cstdint>
#include <cstdio>
#include <vector>

namespace swingtune_property {

constexpr std::uint64_t kSeed = 0x5eedc0de2026ULL;
constexpr int kCases = 200;
constexpr double kTolerance = 1e-9;

struct Rng {
    std::uint64_t state;

    explicit Rng(std::uint64_t seed) : state(seed == 0 ? 1 : seed) {}

    /* Uniform in [0, 1). xorshift64, as in kernel_test.cpp. */
    double uniform()
    {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        return static_cast<double>(state >> 11) * (1.0 / 9007199254740992.0);
    }

    double range(double low, double high)
    {
        return low + (high - low) * uniform();
    }
};

struct Case {
    std::vector<double> t;
    std::vector<double> y;
    double deviation;
    double max_interval;
};

inline int expect(bool ok, int index, const char *what)
{
    if (!ok) {
        std::fprintf(stderr, "FAIL compressor [case %d]: %s\n", index, what);
        return 1;
    }
    return 0;
}

/* Irregular timestamps, strictly increasing. Three signal shapes cycle over
 * the cases: a random walk, level steps, and noise with rare spikes. Every
 * other case runs with no timeout. */
inline Case make_case(int index, Rng &rng)
{
    Case c;
    const std::size_t n = 2 + static_cast<std::size_t>(rng.uniform() * 400.0);
    const int shape = index % 3;
    double t = 0.0;
    double level = rng.range(-10.0, 10.0);

    c.t.reserve(n);
    c.y.reserve(n);
    for (std::size_t i = 0; i < n; ++i) {
        double y;
        if (i > 0) {
            t += rng.range(0.01, 5.0);
        }
        if (shape == 0) {
            level += rng.range(-1.0, 1.0);
            y = level;
        } else if (shape == 1) {
            if (rng.uniform() < 0.05) {
                level = rng.range(-50.0, 50.0);
            }
            y = level;
        } else {
            y = rng.range(-0.5, 0.5);
            if (rng.uniform() < 0.03) {
                y += rng.range(-30.0, 30.0);
            }
        }
        c.t.push_back(t);
        c.y.push_back(y);
    }
    c.deviation = rng.range(0.01, 3.0);
    c.max_interval = index % 2 == 0 ? 0.0 : rng.range(3.0, 60.0);
    return c;
}

/* Runs one case and checks the compressor against its definition: the first
 * and last samples are kept, every kept sample is a raw sample in order, every
 * raw sample between two kept neighbours lies within the deviation of the line
 * joining them, and no kept segment spans past the timeout unless it is a
 * single raw gap. A rejected push must leave the door unchanged. */
inline int check_case(int index, const Case &c)
{
    const std::size_t n = c.t.size();
    std::vector<st_sample> kept;
    std::vector<std::size_t> kept_index;
    st_swingdoor door;
    int failures = 0;

    st_swingdoor_init(&door, c.deviation);
    for (std::size_t i = 0; i < n; ++i) {
        st_sample out;
        const int result = st_swingdoor_push_timeout(&door, c.t[i], c.y[i], c.max_interval, &out);
        failures += expect(result >= 0, index, "valid push was rejected");
        if (result == 1) {
            kept.push_back(out);
        }
    }

    st_sample probe;
    failures += expect(st_swingdoor_push(&door, c.t[n - 1], 0.0, &probe) == -1,
                       index, "repeated timestamp was accepted");
    failures += expect(st_swingdoor_push(&door, c.t[n - 1] - 0.5, 0.0, &probe) == -1,
                       index, "decreasing timestamp was accepted");

    st_sample tail;
    if (st_swingdoor_flush(&door, &tail) == 1) {
        kept.push_back(tail);
    }
    failures += expect(!kept.empty(), index, "nothing was kept");
    if (kept.empty()) {
        return failures;
    }

    std::size_t j = 0;
    for (const st_sample &k : kept) {
        while (j < n && !(c.t[j] == k.t && c.y[j] == k.y)) {
            ++j;
        }
        if (j == n) {
            return failures + expect(false, index,
                                     "kept sample is not a raw sample in order");
        }
        kept_index.push_back(j);
        ++j;
    }

    failures += expect(kept_index.front() == 0, index, "first sample not kept");
    failures += expect(kept_index.back() == n - 1, index, "last sample not kept");

    for (std::size_t k = 0; k + 1 < kept_index.size(); ++k) {
        const std::size_t a = kept_index[k];
        const std::size_t b = kept_index[k + 1];
        const double span = c.t[b] - c.t[a];

        if (c.max_interval > 0.0 && span > c.max_interval) {
            failures += expect(b == a + 1, index,
                               "kept segment spans past the timeout");
        }
        for (std::size_t r = a + 1; r < b; ++r) {
            const double line =
                c.y[a] + (c.y[b] - c.y[a]) * (c.t[r] - c.t[a]) / span;
            if (std::fabs(c.y[r] - line) > c.deviation + kTolerance) {
                failures += expect(false, index,
                                   "raw sample lies outside the deviation band");
                break;
            }
        }
    }
    return failures;
}

/* A straight signal keeps only its ends without a timeout; with one, the
 * compressor must keep a point at each timeout. */
inline int check_timeout_keeps_points()
{
    st_swingdoor door;
    std::vector<st_sample> kept;
    st_sample out;
    int failures = 0;

    st_swingdoor_init(&door, 1.0);
    for (int i = 0; i < 100; ++i) {
        if (st_swingdoor_push_timeout(&door, static_cast<double>(i), 0.0, 10.0, &out) == 1) {
            kept.push_back(out);
        }
    }
    if (st_swingdoor_flush(&door, &out) == 1) {
        kept.push_back(out);
    }
    /* 0, 10, 20 ... 90 forced by the timeout, then the last sample 99. */
    failures += expect(kept.size() == 11, -1, "timeout did not force points");
    failures += expect(kept.back().t == 99.0, -1, "timeout run missed the last sample");

    st_swingdoor_init(&door, 1.0);
    kept.clear();
    for (int i = 0; i < 100; ++i) {
        if (st_swingdoor_push(&door, static_cast<double>(i), 0.0, &out) == 1) {
            kept.push_back(out);
        }
    }
    failures += expect(kept.size() == 1, -1, "straight line kept more than its first sample");
    return failures;
}

/* Non-finite values and timestamps that do not advance are rejected, and the
 * door keeps working afterwards. */
inline int check_rejects_bad_inputs()
{
    st_swingdoor door;
    st_sample out;
    int failures = 0;

    st_swingdoor_init(&door, 0.5);
    failures += expect(st_swingdoor_push(&door, 1.0, 1.0, &out) == 1, -1,
                       "first sample not kept");
    failures += expect(st_swingdoor_push(&door, 1.0, 1.1, &out) == -1, -1,
                       "equal timestamp accepted");
    failures += expect(st_swingdoor_push(&door, 0.5, 1.2, &out) == -1, -1,
                       "decreasing timestamp accepted");
    failures += expect(st_swingdoor_push(&door, NAN, 1.2, &out) == -1, -1,
                       "NaN timestamp accepted");
    failures += expect(st_swingdoor_push(&door, 2.0, INFINITY, &out) == -1, -1,
                       "infinite value accepted");
    failures += expect(st_swingdoor_push(&door, 2.0, 1.3, &out) >= 0, -1,
                       "door unusable after rejected pushes");
    return failures;
}

/* A flush mid-stream starts the next segment with an empty corridor. Before
 * the flush reset, the old slope bounds rejected (3, 10) and re-emitted the
 * kept sample (2, 0). */
inline int check_flush_starts_clean()
{
    st_swingdoor door;
    st_sample out;
    int failures = 0;

    st_swingdoor_init(&door, 0.5);
    st_swingdoor_push(&door, 0.0, 0.0, &out);
    st_swingdoor_push(&door, 1.0, 0.0, &out);
    st_swingdoor_push(&door, 2.0, 0.0, &out);
    failures += expect(st_swingdoor_flush(&door, &out) == 1 && out.t == 2.0,
                       -1, "flush did not keep the last sample");
    failures += expect(st_swingdoor_push(&door, 3.0, 10.0, &out) == 0, -1,
                       "flush left the old corridor in place");
    failures += expect(st_swingdoor_flush(&door, &out) == 1 && out.t == 3.0 &&
                           out.y == 10.0,
                       -1, "segment after flush was not kept");
    return failures;
}

} /* namespace swingtune_property */

/* Runs the seeded property test and the deterministic checks. Returns the
 * number of failed checks; 0 means pass. */
inline int run_compressor_property_tests()
{
    using namespace swingtune_property;
    int failures = 0;
    Rng rng(kSeed);

    for (int i = 0; i < kCases; ++i) {
        failures += check_case(i, make_case(i, rng));
    }
    failures += check_timeout_keeps_points();
    failures += check_rejects_bad_inputs();
    failures += check_flush_starts_clean();
    return failures;
}

#endif /* SWINGTUNE_COMPRESSOR_TEST_H */
