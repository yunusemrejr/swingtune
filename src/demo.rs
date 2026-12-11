//! The seeded demo file: twelve tags, four hours at one reading per second,
//! each with a planted, known answer.
//!
//! White noise on temp1, temp2, flow1, flow2, level and saw has the sigma in
//! `WHITE_NOISE`; `step` and `pump_on` are a setpoint and an on/off status;
//! `constant` never moves; `quantised` is a 12-bit input scaled to 0.01 per
//! count; `coloured` has slow, drifting noise; `noisy` is almost pure noise,
//! so no setting can hold its error to a useful size.

use std::path::{Path, PathBuf};

use plantbench::table::format_timestamp;

/// Name of the file `write_demo` creates.
pub const FILE_NAME: &str = "swingtune-demo.csv";
/// Seed of the xorshift64 generator.
pub const SEED: u64 = 0x9e37_79b9_7f4a_7c15;
/// Readings per tag: four hours at one second.
pub const READINGS: usize = 14_400;
/// 2026-03-02 06:00:00 UTC.
const T0: f64 = 1_772_431_200.0;
/// Planted white-noise sigma of the tags that carry white noise.
pub const WHITE_NOISE: [(&str, f64); 6] = [
    ("temp1", 0.15),
    ("temp2", 0.08),
    ("flow1", 0.06),
    ("flow2", 0.10),
    ("level", 0.05),
    ("saw", 0.04),
];
/// Planted quantisation step of the `quantised` tag (a 12-bit count times this).
pub const QUANT_STEP: f64 = 0.01;
/// Header of the demo file, in column order.
const HEADER: &str =
    "time,temp1,temp2,flow1,flow2,level,saw,step,pump_on,constant,quantised,coloured,noisy";

/// xorshift64 with Box-Muller normals, so the file is the same on every run.
struct Rng(u64);

impl Rng {
    fn next_unit(&mut self) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as f64 / 9_007_199_254_740_992.0
    }

    fn normal(&mut self) -> f64 {
        let u1 = self.next_unit().max(1e-12);
        let u2 = self.next_unit();
        (-2.0 * u1.ln()).sqrt() * (std::f64::consts::TAU * u2).cos()
    }
}

/// The demo file's text.
pub fn demo_text() -> String {
    let mut rng = Rng(SEED);
    let mut out = String::with_capacity(READINGS * 110);
    out.push_str(HEADER);
    out.push('\n');
    let sigma = |name: &str| {
        WHITE_NOISE
            .iter()
            .find(|(n, _)| *n == name)
            .map_or(0.0, |(_, s)| *s)
    };
    let (mut wave, mut slow) = (0.0, 0.0);
    for i in 0..READINGS {
        let x = i as f64;
        let time = format_timestamp(T0 + x);
        let temp1 = 72.0 + 0.002 * x + sigma("temp1") * rng.normal();
        let temp2 = 65.0 + 4.0 * (x / 1500.0).sin() + sigma("temp2") * rng.normal();
        let flow1 = 10.0 + 3.0 * (x / 800.0).sin() + sigma("flow1") * rng.normal();
        let flow2 = 20.0 + 5.0 * (x / 900.0).sin() + sigma("flow2") * rng.normal();
        let level = 5.0 + 3.0 * (x / 2000.0).sin() + sigma("level") * rng.normal();
        let saw = (i % 1000) as f64 / 100.0 + sigma("saw") * rng.normal();
        let step = if i < 4800 {
            3.0
        } else if i < 9600 {
            3.8
        } else {
            3.2
        };
        let pump_on = (i / 1800) % 2;
        let counts = (((x / 800.0).sin() + 1.0) * 2047.5).round();
        let quantised = counts * QUANT_STEP;
        // Two slow filters in a row: the readings drift in waves instead of jittering.
        wave = 0.98 * wave + 0.05 * rng.normal();
        slow = 0.99 * slow + 0.01 * wave;
        let coloured = 50.0 + 20.0 * slow;
        let noisy = 1.0 + 5.0 * rng.normal();
        out.push_str(&format!(
            "{time},{temp1:.6},{temp2:.6},{flow1:.6},{flow2:.6},{level:.6},{saw:.6},{step:.1},{pump_on},2.5,{quantised:.2},{coloured:.6},{noisy:.6}\n"
        ));
    }
    out
}

/// Writes the demo file into `dir` and returns its path.
pub fn write_demo(dir: &Path) -> Result<PathBuf, String> {
    let path = dir.join(FILE_NAME);
    plantbench::output::write_sample(&path, demo_text())
        .map_err(|error| format!("cannot write the demo file {}: {error}", path.display()))?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_demo_text_is_the_same_every_time() {
        assert_eq!(demo_text(), demo_text());
        let text = demo_text();
        assert_eq!(text.lines().count(), READINGS + 1);
        assert!(text
            .lines()
            .nth(1)
            .unwrap()
            .starts_with("2026-03-02 06:00:00"));
        assert!(text
            .lines()
            .last()
            .unwrap()
            .starts_with("2026-03-02 09:59:59"));
    }
}
