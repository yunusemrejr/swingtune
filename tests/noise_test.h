/* noise_test.h — regression tests for the noise estimators and the
 * quantisation floor of the learning layer.
 *
 * Header-only. A test driver includes it and calls
 * swingtune_noise_test::run(), which returns the number of failed checks:
 *   #include "noise_test.h"
 *   int main() { return swingtune_noise_test::run() == 0 ? 0 : 1; }
 * Build with -Icore -Iml (the ml layer includes the core header) and link
 * ml/swingtune_ml.cpp with the core object.
 *
 * Yunus Emre Vurgun & Fable 5.2 — MIT licence.
 */
#ifndef SWINGTUNE_NOISE_TEST_H
#define SWINGTUNE_NOISE_TEST_H

#include "swingtune_ml.h"

#include <cmath>
#include <cstddef>
#include <cstdint>
#include <cstdio>
#include <vector>

namespace swingtune_noise_test {

inline int &failures()
{
    static int count = 0;
    return count;
}

#define NOISE_CHECK(condition)                                                \
    do {                                                                      \
        if (!(condition)) {                                                   \
            std::fprintf(stderr, "FAIL %s:%d: %s\n", __FILE__, __LINE__,      \
                         #condition);                                         \
            ++swingtune_noise_test::failures();                               \
        }                                                                     \
    } while (0)

/* Deterministic generator (SplitMix64 with Box-Muller), so every run sees the
 * same noise. */
class Rng {
public:
    explicit Rng(uint64_t seed) : state_(seed) {}

    /* Uniform in (0, 1], so the logarithm below is always finite. */
    double uniform()
    {
        state_ += 0x9E3779B97F4A7C15ULL;
        uint64_t z = state_;
        z = (z ^ (z >> 30)) * 0xBF58476D1CE4E5B9ULL;
        z = (z ^ (z >> 27)) * 0x94D049BB133111EBULL;
        z ^= z >> 31;
        return (static_cast<double>(z >> 11) + 1.0) * (1.0 / 9007199254740992.0);
    }

    double normal()
    {
        const double two_pi = 6.283185307179586;
        double u1 = uniform();
        double u2 = uniform();
        return std::sqrt(-2.0 * std::log(u1)) * std::cos(two_pi * u2);
    }

private:
    uint64_t state_;
};

inline std::vector<double> make_ramp(size_t n)
{
    std::vector<double> y(n);
    for (size_t i = 0; i < n; ++i) {
        y[i] = 0.37 * static_cast<double>(i);
    }
    return y;
}

inline std::vector<double> make_sine(size_t n)
{
    std::vector<double> y(n);
    for (size_t i = 0; i < n; ++i) {
        y[i] = 3.0 * std::sin(0.01 * static_cast<double>(i));
    }
    return y;
}

inline std::vector<double> make_sawtooth(size_t n)
{
    std::vector<double> y(n);
    for (size_t i = 0; i < n; ++i) {
        y[i] = 0.5 * static_cast<double>(i % 100);
    }
    return y;
}

/* Staircase of 0.25 steps every 50 samples: a quantised signal. */
inline std::vector<double> make_staircase(size_t n)
{
    std::vector<double> y(n);
    for (size_t i = 0; i < n; ++i) {
        y[i] = 0.25 * static_cast<double>(i / 50);
    }
    return y;
}

inline void add_white_noise(std::vector<double> &y, double sigma, uint64_t seed)
{
    Rng rng(seed);
    for (double &value : y) {
        value += sigma * rng.normal();
    }
}

inline bool within_fraction(double value, double expected, double fraction)
{
    return std::fabs(value - expected) <= fraction * std::fabs(expected);
}

/* A noiseless ramp, sine and sawtooth, and a constant, all succeed with
 * sigma 0 when the coefficients carry no spread. */
inline void test_zero_sigma_is_success()
{
    st_noise noise;

    std::vector<double> constant(100, 1.0);
    NOISE_CHECK(st_noise_sigma(constant.data(), constant.size(), &noise) == ST_OK);
    NOISE_CHECK(noise.ok == 1);
    NOISE_CHECK(noise.sigma == 0.0);
    NOISE_CHECK(noise.white == 1);

    std::vector<double> sawtooth = make_sawtooth(2000);
    NOISE_CHECK(st_noise_sigma(sawtooth.data(), sawtooth.size(), &noise) == ST_OK);
    NOISE_CHECK(noise.ok == 1);
    NOISE_CHECK(noise.sigma_haar == 0.0);
    NOISE_CHECK(noise.sigma_second == 0.0);
    NOISE_CHECK(noise.sigma == 0.0);
}

/* The noiseless ramp, sine and sawtooth estimate (near) zero. The sine keeps
 * a small Haar residual that grows with its slope: about 0.7 % of amplitude
 * for this sampling, so it is checked against 1 % of amplitude. */
inline void test_noiseless_estimates_near_zero()
{
    st_noise noise;

    std::vector<double> ramp = make_ramp(2000);
    NOISE_CHECK(st_noise_sigma(ramp.data(), ramp.size(), &noise) == ST_OK);
    NOISE_CHECK(noise.sigma_haar < 1e-9);
    NOISE_CHECK(noise.sigma_second < 1e-9);

    std::vector<double> sine = make_sine(2000);
    NOISE_CHECK(st_noise_sigma(sine.data(), sine.size(), &noise) == ST_OK);
    const double sine_tolerance = 0.01 * 3.0;
    NOISE_CHECK(noise.sigma_haar < sine_tolerance);
    NOISE_CHECK(noise.sigma_second < sine_tolerance);

    std::vector<double> sawtooth = make_sawtooth(2000);
    NOISE_CHECK(st_noise_sigma(sawtooth.data(), sawtooth.size(), &noise) == ST_OK);
    NOISE_CHECK(noise.sigma_haar < 1e-9);
    NOISE_CHECK(noise.sigma_second < 1e-9);
}

/* White noise of known sigma on a ramp, a sine and a sawtooth is recovered
 * within 15 % by both estimators and by the selected sigma. */
inline void test_known_white_noise_recovered()
{
    const double sigma = 2.0;
    const size_t n = 4000;

    struct Case {
        const char *name;
        std::vector<double> y;
        uint64_t seed;
    };
    std::vector<Case> cases = {
        {"ramp", make_ramp(n), 11},
        {"sine", make_sine(n), 22},
        {"sawtooth", make_sawtooth(n), 33},
    };

    for (Case &c : cases) {
        add_white_noise(c.y, sigma, c.seed);
        st_noise noise;
        NOISE_CHECK(st_noise_sigma(c.y.data(), c.y.size(), &noise) == ST_OK);
        NOISE_CHECK(noise.ok == 1);
        if (!within_fraction(noise.sigma_haar, sigma, 0.15) ||
            !within_fraction(noise.sigma_second, sigma, 0.15) ||
            !within_fraction(noise.sigma, sigma, 0.15)) {
            std::fprintf(stderr,
                         "FAIL %s: haar %.6f second %.6f selected %.6f\n",
                         c.name, noise.sigma_haar, noise.sigma_second,
                         noise.sigma);
            ++failures();
        }
    }
}

/* A quantised tag: the floor is step / sqrt(12) when the noise estimate is
 * zero, and the estimate wins once it is larger than the floor. */
inline void test_quantisation_floor()
{
    const double step = 0.25;
    const double floor_expected = step / std::sqrt(12.0);

    std::vector<double> stairs = make_staircase(2000);
    st_classification cls;
    NOISE_CHECK(st_classify(stairs.data(), stairs.size(), &cls) == ST_OK);
    NOISE_CHECK(cls.has_grid == 1);
    NOISE_CHECK(std::fabs(cls.grid_step - step) < 1e-12);

    st_noise noise;
    NOISE_CHECK(st_noise_sigma(stairs.data(), stairs.size(), &noise) == ST_OK);
    NOISE_CHECK(noise.sigma == 0.0);

    double effective = -1.0;
    NOISE_CHECK(st_effective_sigma(&cls, &noise, &effective) == ST_OK);
    NOISE_CHECK(std::fabs(effective - floor_expected) < 1e-12);

    std::vector<double> noisy = make_staircase(4000);
    add_white_noise(noisy, 0.5, 44);
    NOISE_CHECK(st_classify(noisy.data(), noisy.size(), &cls) == ST_OK);
    NOISE_CHECK(st_noise_sigma(noisy.data(), noisy.size(), &noise) == ST_OK);
    NOISE_CHECK(noise.sigma > floor_expected);
    NOISE_CHECK(st_effective_sigma(&cls, &noise, &effective) == ST_OK);
    NOISE_CHECK(effective == noise.sigma);
}

/* A noiseless constant has no grid and no noise: the effective sigma is zero,
 * which the caller reports as no measurable noise. */
inline void test_no_measurable_noise()
{
    std::vector<double> constant(100, 1.0);
    st_classification cls;
    st_noise noise;
    NOISE_CHECK(st_classify(constant.data(), constant.size(), &cls) == ST_OK);
    NOISE_CHECK(st_noise_sigma(constant.data(), constant.size(), &noise) == ST_OK);

    double effective = -1.0;
    NOISE_CHECK(st_effective_sigma(&cls, &noise, &effective) == ST_OK);
    NOISE_CHECK(effective == 0.0);
}

inline void test_effective_sigma_arguments()
{
    st_classification cls = {};
    st_noise noise = {};
    double effective = 0.0;

    NOISE_CHECK(st_effective_sigma(0, &noise, &effective) == ST_ERR_NULL);
    NOISE_CHECK(st_effective_sigma(&cls, 0, &effective) == ST_ERR_NULL);
    NOISE_CHECK(st_effective_sigma(&cls, &noise, 0) == ST_ERR_NULL);

    noise.ok = 0;
    NOISE_CHECK(st_effective_sigma(&cls, &noise, &effective) == ST_ERR_NODATA);
}

inline int run()
{
    test_zero_sigma_is_success();
    test_noiseless_estimates_near_zero();
    test_known_white_noise_recovered();
    test_quantisation_floor();
    test_no_measurable_noise();
    test_effective_sigma_arguments();
    if (failures() == 0) {
        std::fprintf(stderr, "noise tests: all checks passed\n");
    } else {
        std::fprintf(stderr, "noise tests: %d check(s) failed\n", failures());
    }
    return failures();
}

} /* namespace swingtune_noise_test */

#endif /* SWINGTUNE_NOISE_TEST_H */
