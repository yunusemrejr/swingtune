/* kernel_test.cpp — tests for the streaming core and the learning layer.
 *
 * Yunus Emre Vurgun & Fable 5.2 — MIT licence.
 *
 * Build and run through ci/sanitize.sh, or directly:
 *   clang -std=c99 -c core/swingtune_core.c
 *   clang++ -std=c++17 tests/kernel_test.cpp swungtune_core.o \
 *       ml/swingtune_ml.cpp -Icore -Iml -o kernel_test
 */
#include "swingtune_core.h"
#include "swingtune_ml.h"
#include "noise_test.h"
#include "compressor_test.h"

#include <cmath>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <vector>

namespace {

int failures = 0;

#define CHECK(condition)                                                     \
    do {                                                                     \
        if (!(condition)) {                                                  \
            std::fprintf(stderr, "FAIL %s:%d: %s\n", __FILE__, __LINE__,     \
                         #condition);                                        \
            ++failures;                                                      \
        }                                                                    \
    } while (0)

struct Rng {
    std::uint64_t state;

    explicit Rng(std::uint64_t seed) : state(seed == 0 ? 1 : seed) {}

    std::uint64_t next_u64()
    {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        return state;
    }

    double uniform()
    {
        return (next_u64() >> 11) * (1.0 / 9007199254740992.0);
    }

    double normal()
    {
        double u1 = uniform();
        double u2 = uniform();
        if (u1 <= 0.0) {
            u1 = 1e-12;
        }
        return std::sqrt(-2.0 * std::log(u1)) *
               std::cos(6.283185307179586 * u2);
    }
};

struct Stream {
    std::vector<double> t;
    std::vector<double> y;
};

Stream make_stream(int kind, size_t n, Rng &rng)
{
    Stream stream;
    stream.t.resize(n);
    stream.y.resize(n);
    double walk = 0.0;
    for (size_t i = 0; i < n; ++i) {
        stream.t[i] = static_cast<double>(i) + static_cast<double>(i % 4) * 0.1;
        double x = 0.0;
        switch (kind % 8) {
        case 0:
            x = rng.normal();
            break;
        case 1:
            walk += rng.normal() * 0.2;
            x = walk;
            break;
        case 2:
            x = 5.0 * std::sin(static_cast<double>(i) * 0.05) +
                0.05 * rng.normal();
            break;
        case 3:
            x = 0.02 * static_cast<double>(i) + 0.01 * rng.normal();
            break;
        case 4:
            x = (i / 37) % 2 == 0 ? -5.0 : 5.0;
            break;
        case 5:
            x = 0.1 * rng.normal() + (i % 61 == 0 ? 20.0 : 0.0);
            break;
        case 6: {
            double phase = static_cast<double>(i % 50) / 50.0;
            x = phase < 0.5 ? 1.0 : -1.0;
            break;
        }
        default:
            x = static_cast<double>(i % 40) / 40.0 * 10.0;
            break;
        }
        stream.y[i] = x;
    }
    return stream;
}

struct Kept {
    std::vector<double> t;
    std::vector<double> y;
};

Kept compress(const Stream &stream, double deviation)
{
    Kept kept;
    st_swingdoor door;
    st_swingdoor_init(&door, deviation);
    for (size_t i = 0; i < stream.y.size(); ++i) {
        st_sample out;
        int result = st_swingdoor_push(&door, stream.t[i], stream.y[i], &out);
        CHECK(result >= 0);
        if (result == 1) {
            kept.t.push_back(out.t);
            kept.y.push_back(out.y);
        }
    }
    st_sample out;
    if (st_swingdoor_flush(&door, &out) == 1) {
        kept.t.push_back(out.t);
        kept.y.push_back(out.y);
    }
    return kept;
}

double max_reconstruction_error(const Stream &stream, const Kept &kept)
{
    double worst = 0.0;
    size_t segment = 0;
    for (size_t i = 0; i < stream.y.size(); ++i) {
        while (segment + 1 < kept.t.size() && kept.t[segment + 1] <= stream.t[i]) {
            ++segment;
        }
        double approximation;
        if (segment + 1 >= kept.t.size()) {
            approximation = kept.y[segment];
            if (stream.t[i] < kept.t[0]) {
                approximation = kept.y[0];
            }
        } else {
            double t0 = kept.t[segment];
            double t1 = kept.t[segment + 1];
            double y0 = kept.y[segment];
            double y1 = kept.y[segment + 1];
            approximation = t0 == t1 ? y1
                                     : y0 + (y1 - y0) *
                                                (stream.t[i] - t0) / (t1 - t0);
        }
        worst = std::max(worst, std::fabs(stream.y[i] - approximation));
    }
    return worst;
}

void test_exception_filter()
{
    st_exception_filter filter;
    st_exception_init(&filter, 0.5);
    st_sample out;

    CHECK(st_exception_push(&filter, 0.0, 1.0, &out) == 1);
    CHECK(out.t == 0.0 && out.y == 1.0);
    CHECK(st_exception_push(&filter, 1.0, 1.2, &out) == 0);
    CHECK(st_exception_push(&filter, 2.0, 1.6, &out) == 1);
    CHECK(out.t == 2.0 && out.y == 1.6);
    CHECK(st_exception_push(&filter, 3.0, 1.7, &out) == 0);
    CHECK(st_exception_flush(&filter, &out) == 1);
    CHECK(out.t == 3.0 && out.y == 1.7);
    CHECK(st_exception_flush(&filter, &out) == 0);

    st_exception_init(&filter, 0.0);
    CHECK(st_exception_push(&filter, 0.0, 1.0, &out) == 1);
    CHECK(st_exception_push(&filter, 1.0, 1.0, &out) == 1);

    CHECK(st_exception_push(0, 0.0, 1.0, &out) == -1);
    CHECK(st_exception_push(&filter, 0.0, 1.0, 0) == -1);
    CHECK(st_exception_flush(0, &out) == -1);
    st_exception_init(0, 1.0);
}

void test_swingdoor_basics()
{
    st_swingdoor door;
    st_sample out;
    st_swingdoor_init(&door, 1.0);
    CHECK(st_swingdoor_push(&door, 0.0, 5.0, &out) == 1);
    CHECK(out.t == 0.0 && out.y == 5.0);
    CHECK(st_swingdoor_flush(&door, &out) == 0);

    st_swingdoor_init(&door, 1.0);
    size_t stored = 0;
    for (int i = 0; i < 100; ++i) {
        int result = st_swingdoor_push(&door, static_cast<double>(i), 3.0, &out);
        CHECK(result >= 0);
        stored += static_cast<size_t>(result);
    }
    CHECK(stored == 1); /* only the first sample of a constant is kept */
    CHECK(st_swingdoor_flush(&door, &out) == 1);
    CHECK(out.t == 99.0 && out.y == 3.0);
    CHECK(st_swingdoor_flush(&door, &out) == 0);

    CHECK(st_swingdoor_push(0, 0.0, 1.0, &out) == -1);
    CHECK(st_swingdoor_push(&door, 0.0, 1.0, 0) == -1);
    CHECK(st_swingdoor_flush(0, &out) == -1);
}

void test_swingdoor_guarantee()
{
    Rng rng(0x5eed1234u);
    const size_t n = 400;
    size_t checked = 0;

    for (int kind = 0; kind < 8; ++kind) {
        Stream stream = make_stream(kind, n, rng);
        double low = stream.y[0];
        double high = stream.y[0];
        for (double value : stream.y) {
            low = std::min(low, value);
            high = std::max(high, value);
        }
        double span = high - low;
        if (span <= 0.0) {
            span = 1.0;
        }
        const double fractions[] = {0.001, 0.01, 0.05, 0.2, 1.0};
        for (double fraction : fractions) {
            double deviation = span * fraction;
            Kept kept = compress(stream, deviation);
            CHECK(!kept.t.empty());
            CHECK(kept.t.front() == stream.t.front());
            CHECK(kept.t.back() == stream.t.back());
            CHECK(kept.t.size() <= stream.t.size());

            double worst = max_reconstruction_error(stream, kept);
            CHECK(worst <= deviation + 1e-9);
            ++checked;

            /* Kept samples are raw samples, in order. */
            size_t cursor = 0;
            for (size_t k = 0; k < kept.t.size(); ++k) {
                while (cursor < stream.t.size() &&
                       !(stream.t[cursor] == kept.t[k] &&
                         stream.y[cursor] == kept.y[k])) {
                    ++cursor;
                }
                CHECK(cursor < stream.t.size());
                if (cursor < stream.t.size()) {
                    ++cursor;
                }
            }
        }
    }
    CHECK(checked == 40);

    /* Systematic sweeps over 200 seeded signals, as the brief asks. */
    size_t signals = 0;
    for (int seed = 0; seed < 200; ++seed) {
        Rng signal_rng(static_cast<std::uint64_t>(seed) * 7919u + 17u);
        Stream stream = make_stream(seed % 8, 300, signal_rng);
        double low = stream.y[0];
        double high = stream.y[0];
        for (double value : stream.y) {
            low = std::min(low, value);
            high = std::max(high, value);
        }
        double span = high - low;
        if (span <= 0.0) {
            span = 1.0;
        }
        double deviation = span * (0.005 + 0.05 * (seed % 10));
        Kept kept = compress(stream, deviation);
        CHECK(!kept.t.empty());
        double worst = max_reconstruction_error(stream, kept);
        CHECK(worst <= deviation + 1e-9);
        ++signals;
    }
    CHECK(signals == 200);
}

void test_classification()
{
    st_classification c;

    std::vector<double> constant(500, 7.25);
    CHECK(st_classify(constant.data(), constant.size(), &c) == ST_OK);
    CHECK(c.type == ST_TYPE_CONSTANT);
    CHECK(c.distinct == 1);

    std::vector<double> two_level;
    for (int i = 0; i < 500; ++i) {
        two_level.push_back(i % 3 == 0 ? -1.0 : 1.0);
    }
    CHECK(st_classify(two_level.data(), two_level.size(), &c) == ST_OK);
    CHECK(c.type == ST_TYPE_DISCRETE);
    CHECK(c.distinct == 2);
    CHECK(c.has_grid == 1);

    std::vector<double> sine;
    for (int i = 0; i < 2000; ++i) {
        sine.push_back(std::sin(static_cast<double>(i) * 0.01));
    }
    CHECK(st_classify(sine.data(), sine.size(), &c) == ST_OK);
    CHECK(c.type == ST_TYPE_ANALOG);
    CHECK(c.distinct > 12);

    std::vector<double> quantised;
    for (int i = 0; i < 4096; ++i) {
        double value = std::sin(static_cast<double>(i) * 0.003);
        double level = std::floor((value + 1.0) / 2.0 * 4095.0 + 0.5);
        quantised.push_back(-1.0 + level * (2.0 / 4095.0));
    }
    CHECK(st_classify(quantised.data(), quantised.size(), &c) == ST_OK);
    CHECK(c.type == ST_TYPE_ANALOG);
    CHECK(c.has_grid == 1);
    CHECK(std::fabs(c.grid_step - 2.0 / 4095.0) < 2.0 / 4095.0 * 1e-6);
    CHECK(c.levels > 3000 && c.levels <= 4096);

    std::vector<double> mostly_grid;
    for (int i = 0; i < 6000; ++i) {
        mostly_grid.push_back(static_cast<double>(i) * 0.01);
    }
    mostly_grid.push_back(12.345);
    CHECK(st_classify(mostly_grid.data(), mostly_grid.size(), &c) == ST_OK);
    CHECK(c.has_grid == 1);
    CHECK(std::fabs(c.grid_step - 0.01) < 1e-8);
    CHECK(c.levels > 4096);

    CHECK(st_classify(0, 0, &c) == ST_ERR_NODATA);
    CHECK(st_classify(sine.data(), sine.size(), 0) == ST_ERR_NULL);
    CHECK(st_classify(0, 5, &c) == ST_ERR_NULL);
}

void test_noise()
{
    st_noise noise;
    Rng rng(99);
    std::vector<double> white;
    for (int i = 0; i < 4000; ++i) {
        white.push_back(2.0 * rng.normal());
    }
    CHECK(st_noise_sigma(white.data(), white.size(), &noise) == ST_OK);
    CHECK(noise.ok == 1);
    CHECK(noise.white == 1);
    CHECK(noise.sigma > 2.0 * 0.85 && noise.sigma < 2.0 * 1.15);

    std::vector<double> constant(100, 1.0);
    CHECK(st_noise_sigma(constant.data(), constant.size(), &noise) == ST_OK);
    CHECK(noise.ok == 1);
    CHECK(noise.sigma == 0.0);

    std::vector<double> short_run(4, 1.0);
    CHECK(st_noise_sigma(short_run.data(), short_run.size(), &noise) ==
          ST_ERR_NODATA);

    std::vector<double> smooth;
    for (int i = 0; i < 2000; ++i) {
        smooth.push_back(3.0 * std::sin(static_cast<double>(i) * 0.01));
    }
    CHECK(st_noise_sigma(smooth.data(), smooth.size(), &noise) == ST_OK);
    CHECK(noise.white == 0);
    CHECK(noise.sigma == std::max(noise.sigma_haar, noise.sigma_second));

    CHECK(st_noise_sigma(0, 10, &noise) == ST_ERR_NULL);
    CHECK(st_noise_sigma(white.data(), white.size(), 0) == ST_ERR_NULL);
}

void test_simulation_and_recommendation()
{
    Rng rng(4242);
    const size_t n = 1500;
    std::vector<double> t(n);
    std::vector<double> y(n);
    for (size_t i = 0; i < n; ++i) {
        t[i] = static_cast<double>(i);
        y[i] = 10.0 + rng.normal();
    }
    const double deviations[] = {0.1, 0.25, 0.5, 1.0, 2.0, 5.0};
    st_sim_point sims[6];
    CHECK(st_simulate(t.data(), y.data(), n, deviations, 6, 0.0, sims) == ST_OK);
    for (int i = 0; i < 6; ++i) {
        CHECK(sims[i].deviation == deviations[i]);
        CHECK(sims[i].kept >= 1 && sims[i].kept <= n);
        CHECK(sims[i].max_error >= sims[i].rmse - 1e-12);
        CHECK(sims[i].rmse >= 0.0);
        CHECK(std::fabs(sims[i].ratio -
                        static_cast<double>(n) /
                            static_cast<double>(sims[i].kept)) < 1e-9);
    }
    /* At the smallest deviation almost nothing is lost. */
    CHECK(sims[0].rmse < 0.3);
    CHECK(sims[0].kept > n / 2);

    st_recommendation recommendation;
    CHECK(st_recommend(sims, 6, 1.0, 0.0, &recommendation) == ST_OK);
    CHECK(recommendation.found == 1);
    CHECK(recommendation.deviation >= 1.0);
    for (int i = 0; i < 6; ++i) {
        if (deviations[i] > recommendation.deviation) {
            CHECK(sims[i].rmse > 1.0);
        }
    }

    CHECK(st_recommend(sims, 6, 0.0, 0.0, &recommendation) == ST_OK);
    CHECK(recommendation.found == 1);
    CHECK(recommendation.deviation == 5.0);

    CHECK(st_recommend(sims, 6, 1e-9, 0.0, &recommendation) == ST_OK);
    CHECK(recommendation.found == 0);
    CHECK(recommendation.deviation == 0.0); /* invalid unless found */

    CHECK(st_simulate(t.data(), y.data(), n, deviations, 0, 0.0, sims) ==
          ST_ERR_NODATA);
    double bad[2] = {1.0, 0.5};
    CHECK(st_simulate(t.data(), y.data(), n, bad, 2, 0.0, sims) == ST_ERR_ARG);
    CHECK(st_simulate(0, y.data(), n, deviations, 6, 0.0, sims) == ST_ERR_NULL);
    CHECK(st_simulate(t.data(), y.data(), n, deviations, 6, 0.0, 0) == ST_ERR_NULL);
    CHECK(st_recommend(0, 6, 1.0, 0.0, &recommendation) == ST_ERR_NULL);
}

void test_simulation_timeout()
{
    /* A slow drift with a tiny wobble: the deadband (0.25) passes a sample
     * about every 250 s. Without a timeout the straight run keeps a handful of
     * points; with a 100 s timeout every gap that long keeps both its ends. */
    const size_t n = 2000;
    std::vector<double> t(n);
    std::vector<double> y(n);
    for (size_t i = 0; i < n; ++i) {
        t[i] = static_cast<double>(i);
        y[i] = 0.001 * t[i] + ((i % 2) ? 0.002 : -0.002);
    }
    const double deviations[] = {0.5};
    st_sim_point free_run;
    st_sim_point timed;
    CHECK(st_simulate(t.data(), y.data(), n, deviations, 1, 0.0, &free_run) == ST_OK);
    CHECK(st_simulate(t.data(), y.data(), n, deviations, 1, 100.0, &timed) == ST_OK);
    CHECK(free_run.kept < 10);
    CHECK(timed.kept > free_run.kept);
    CHECK(timed.kept >= 8);
    CHECK(st_simulate(t.data(), y.data(), n, deviations, 1, -1.0, &timed) == ST_ERR_ARG);
}

void test_deviation_grid()
{
    double grid[24];
    CHECK(st_deviation_grid(2.0, 100.0, grid) == ST_OK);
    CHECK(grid[0] == 0.5 && grid[23] == 60.0);
    double ratio = grid[1] / grid[0];
    for (int i = 1; i < 24; ++i)
        CHECK(std::fabs(grid[i] / grid[i - 1] / ratio - 1.0) < 1e-12);
    CHECK(st_deviation_grid(0.0, 100.0, grid) == ST_OK);
    CHECK(std::fabs(grid[0] - 0.001) < 1e-15 && grid[23] == 5.0);
    grid[0] = 42.0;
    CHECK(st_deviation_grid(0.0, 0.0, grid) == ST_CONSTANT_SIGNAL);
    CHECK(grid[0] == 42.0);
    CHECK(st_deviation_grid(-1.0, 1.0, grid) == ST_ERR_ARG);
    CHECK(st_deviation_grid(1.0, 1.0, nullptr) == ST_ERR_NULL);
}

void test_duplicate_timestamps()
{
    st_swingdoor door;
    st_swingdoor_init(&door, 0.5);
    st_sample out;
    CHECK(st_swingdoor_push(&door, 1.0, 1.0, &out) == 1);
    CHECK(st_swingdoor_push(&door, 1.0, 1.1, &out) == -1);
    CHECK(st_swingdoor_push(&door, 0.5, 1.2, &out) == -1);
    CHECK(st_swingdoor_push(&door, 2.0, 1.3, &out) >= 0);
    CHECK(std::isfinite(door.lower) || door.lower == -INFINITY);
}

} /* namespace */

int main()
{
    test_exception_filter();
    test_swingdoor_basics();
    test_swingdoor_guarantee();
    failures += run_compressor_property_tests();
    test_classification();
    test_noise();
    failures += swingtune_noise_test::run();
    test_simulation_and_recommendation();
    test_simulation_timeout();
    test_deviation_grid();
    test_duplicate_timestamps();

    if (failures != 0) {
        std::fprintf(stderr, "%d check(s) failed\n", failures);
        return EXIT_FAILURE;
    }
    std::printf("swingtune kernel tests: all checks passed\n");
    return EXIT_SUCCESS;
}
