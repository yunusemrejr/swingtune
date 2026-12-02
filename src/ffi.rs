//! Safe Rust wrappers for the C core and the C++ learning layer.
//!
//! This module is the only place in the crate that uses `unsafe`. Every
//! pointer handed to the kernels points at a checked, contiguous slice, and
//! every output struct is initialised before it is read.

use std::ffi::{c_char, c_int, CStr};

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
struct StSample {
    t: f64,
    y: f64,
}

#[repr(C)]
#[derive(Clone, Copy, Debug)]
struct StClassification {
    tag_type: c_int,
    distinct: usize,
    has_grid: c_int,
    grid_step: f64,
    levels: usize,
}

#[repr(C)]
#[derive(Clone, Copy, Debug)]
struct StNoise {
    ok: c_int,
    sigma_haar: f64,
    sigma_second: f64,
    sigma: f64,
    white: c_int,
}

#[repr(C)]
#[derive(Clone, Copy, Debug)]
struct StSimPoint {
    deviation: f64,
    kept: usize,
    ratio: f64,
    rmse: f64,
    max_error: f64,
}

#[repr(C)]
#[derive(Clone, Copy, Debug)]
struct StRecommendation {
    found: c_int,
    index: usize,
    deviation: f64,
}

unsafe extern "C" {
    fn st_exception_init(filter: *mut StExceptionFilter, exception: f64);
    fn st_exception_push(
        filter: *mut StExceptionFilter,
        t: f64,
        y: f64,
        out: *mut StSample,
    ) -> c_int;
    fn st_exception_flush(filter: *mut StExceptionFilter, out: *mut StSample) -> c_int;
    fn st_swingdoor_init(door: *mut StSwingDoor, deviation: f64);
    fn st_swingdoor_push_timeout(
        door: *mut StSwingDoor,
        t: f64,
        y: f64,
        max_interval: f64,
        out: *mut StSample,
    ) -> c_int;
    fn st_swingdoor_flush(door: *mut StSwingDoor, out: *mut StSample) -> c_int;
    fn st_classify(y: *const f64, n: usize, out: *mut StClassification) -> c_int;
    fn st_noise_sigma(y: *const f64, n: usize, out: *mut StNoise) -> c_int;
    fn st_deviation_grid(noise_floor: f64, span: f64, out: *mut f64) -> c_int;
    fn st_effective_sigma(
        cls: *const StClassification,
        noise: *const StNoise,
        out: *mut f64,
    ) -> c_int;
    fn st_simulate(
        t: *const f64,
        y: *const f64,
        n: usize,
        deviations: *const f64,
        m: usize,
        max_interval: f64,
        out: *mut StSimPoint,
    ) -> c_int;
    fn st_recommend(
        sims: *const StSimPoint,
        m: usize,
        rmse_limit: f64,
        max_error_limit: f64,
        out: *mut StRecommendation,
    ) -> c_int;
    fn plb_status_string(status: c_int) -> *const c_char;
}

#[repr(C)]
#[derive(Clone, Copy, Debug)]
struct StExceptionFilter {
    exception: f64,
    has_reported: c_int,
    reported: StSample,
    has_last: c_int,
    last: StSample,
}

#[repr(C)]
#[derive(Clone, Copy, Debug)]
struct StSwingDoor {
    deviation: f64,
    has_start: c_int,
    start: StSample,
    best: StSample,
    has_best: c_int,
    lower: f64,
    upper: f64,
}

fn status_message(status: c_int) -> String {
    if status == 0 {
        return "ok".to_string();
    }
    unsafe {
        let pointer = plb_status_string(status);
        if pointer.is_null() {
            return format!("status {status}");
        }
        CStr::from_ptr(pointer).to_string_lossy().into_owned()
    }
}

/// Kind of tag found by the classifier.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TagType {
    Unknown,
    Constant,
    Discrete,
    Analog,
}

impl TagType {
    pub fn label(self) -> &'static str {
        match self {
            Self::Unknown => "unknown",
            Self::Constant => "constant",
            Self::Discrete => "discrete/step",
            Self::Analog => "analog",
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Classification {
    pub tag_type: TagType,
    pub distinct: usize,
    pub grid_step: Option<f64>,
    pub levels: usize,
}

/// Estimates of the noise level and whether the two estimators agree.
#[derive(Clone, Copy, Debug)]
pub struct Noise {
    pub sigma: f64,
    pub sigma_haar: f64,
    pub sigma_second: f64,
    pub white: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct SimPoint {
    pub deviation: f64,
    pub kept: usize,
    pub ratio: f64,
    pub rmse: f64,
    pub max_error: f64,
}

#[derive(Clone, Copy, Debug)]
pub struct Recommendation {
    pub found: bool,
    pub index: usize,
}

/// Classifies one tag. Returns `None` when there are no finite values.
pub fn classify(y: &[f64]) -> Option<Classification> {
    let mut out = StClassification {
        tag_type: 0,
        distinct: 0,
        has_grid: 0,
        grid_step: 0.0,
        levels: 0,
    };
    let status = unsafe { st_classify(y.as_ptr(), y.len(), &mut out) };
    if status != 0 {
        return None;
    }
    let tag_type = match out.tag_type {
        1 => TagType::Constant,
        2 => TagType::Discrete,
        3 => TagType::Analog,
        _ => TagType::Unknown,
    };
    Some(Classification {
        tag_type,
        distinct: out.distinct,
        grid_step: if out.has_grid != 0 {
            Some(out.grid_step)
        } else {
            None
        },
        levels: out.levels,
    })
}

/// Estimates noise by the Haar and second-difference MAD estimators.
pub fn noise_sigma(y: &[f64]) -> Option<Noise> {
    let mut out = StNoise {
        ok: 0,
        sigma_haar: 0.0,
        sigma_second: 0.0,
        sigma: 0.0,
        white: 0,
    };
    let status = unsafe { st_noise_sigma(y.as_ptr(), y.len(), &mut out) };
    if status != 0 || out.ok == 0 {
        return None;
    }
    Some(Noise {
        sigma: out.sigma,
        sigma_haar: out.sigma_haar,
        sigma_second: out.sigma_second,
        white: out.white != 0,
    })
}

/// Builds the kernel's deviation grid. Returns the noise floor the grid is
/// built from (the noise estimate, never below the quantisation floor; zero
/// when nothing measurable) and the 24 compression deviations.
pub fn deviation_grid(
    classification: Classification,
    noise: Noise,
    span: f64,
) -> Result<(f64, Vec<f64>), String> {
    let cls = StClassification {
        tag_type: 0,
        distinct: classification.distinct,
        has_grid: i32::from(classification.grid_step.is_some()),
        grid_step: classification.grid_step.unwrap_or(0.0),
        levels: classification.levels,
    };
    let estimate = StNoise {
        ok: 1,
        sigma_haar: noise.sigma_haar,
        sigma_second: noise.sigma_second,
        sigma: noise.sigma,
        white: i32::from(noise.white),
    };
    let mut floor = 0.0;
    let status = unsafe { st_effective_sigma(&cls, &estimate, &mut floor) };
    if status != 0 {
        return Err(status_message(status));
    }
    let mut grid = vec![0.0; 24];
    let status = unsafe { st_deviation_grid(floor, span, grid.as_mut_ptr()) };
    if status != 0 {
        return Err(status_message(status));
    }
    Ok((floor, grid))
}

/// Simulates the archive for each compression deviation.
pub fn simulate(
    t: &[f64],
    y: &[f64],
    deviations: &[f64],
    max_interval: f64,
) -> Result<Vec<SimPoint>, String> {
    if t.len() != y.len() {
        return Err(format!(
            "expected the same number of times and values, got {} and {}",
            t.len(),
            y.len()
        ));
    }
    let mut out = vec![
        StSimPoint {
            deviation: 0.0,
            kept: 0,
            ratio: 0.0,
            rmse: 0.0,
            max_error: 0.0,
        };
        deviations.len()
    ];
    let status = unsafe {
        st_simulate(
            t.as_ptr(),
            y.as_ptr(),
            t.len(),
            deviations.as_ptr(),
            deviations.len(),
            max_interval,
            out.as_mut_ptr(),
        )
    };
    if status != 0 {
        return Err(status_message(status));
    }
    Ok(out
        .into_iter()
        .map(|point| SimPoint {
            deviation: point.deviation,
            kept: point.kept,
            ratio: point.ratio,
            rmse: point.rmse,
            max_error: point.max_error,
        })
        .collect())
}

/// Largest deviation meeting both limits. A limit <= 0 is ignored.
pub fn recommend(
    sims: &[SimPoint],
    rmse_limit: f64,
    max_error_limit: f64,
) -> Result<Recommendation, String> {
    let points: Vec<StSimPoint> = sims
        .iter()
        .map(|p| StSimPoint {
            deviation: p.deviation,
            kept: p.kept,
            ratio: p.ratio,
            rmse: p.rmse,
            max_error: p.max_error,
        })
        .collect();
    let mut out = StRecommendation {
        found: 0,
        index: 0,
        deviation: 0.0,
    };
    let status = unsafe {
        st_recommend(
            points.as_ptr(),
            points.len(),
            rmse_limit,
            max_error_limit,
            &mut out,
        )
    };
    if status != 0 {
        return Err(status_message(status));
    }
    Ok(Recommendation {
        found: out.found != 0,
        index: out.index,
    })
}

/// Runs the core's streaming deadband filter and swinging door over one tag
/// and returns the kept samples: what a historian would store at this
/// deviation. The exception deviation is half the compression deviation.
pub fn archive(
    t: &[f64],
    y: &[f64],
    deviation: f64,
    max_interval: f64,
) -> Result<Vec<(f64, f64)>, String> {
    if t.len() != y.len() {
        return Err(format!(
            "expected the same number of times and values, got {} and {}",
            t.len(),
            y.len()
        ));
    }
    let mut filter = StExceptionFilter {
        exception: 0.0,
        has_reported: 0,
        reported: StSample::default(),
        has_last: 0,
        last: StSample::default(),
    };
    let mut door = StSwingDoor {
        deviation: 0.0,
        has_start: 0,
        start: StSample::default(),
        best: StSample::default(),
        has_best: 0,
        lower: 0.0,
        upper: 0.0,
    };
    unsafe {
        st_exception_init(&mut filter, deviation * 0.5);
        st_swingdoor_init(&mut door, deviation);
    }
    let mut kept = Vec::new();
    let mut feed = |door: &mut StSwingDoor, sample: StSample| -> Result<(), String> {
        let mut out = StSample::default();
        let status =
            unsafe { st_swingdoor_push_timeout(door, sample.t, sample.y, max_interval, &mut out) };
        match status {
            0 => Ok(()),
            1 => {
                kept.push((out.t, out.y));
                Ok(())
            }
            _ => Err(status_message(status)),
        }
    };
    for (&time, &value) in t.iter().zip(y) {
        let mut reported = StSample::default();
        let status = unsafe { st_exception_push(&mut filter, time, value, &mut reported) };
        match status {
            0 => {}
            1 => feed(&mut door, reported)?,
            _ => return Err(status_message(status)),
        }
    }
    let mut tail = StSample::default();
    match unsafe { st_exception_flush(&mut filter, &mut tail) } {
        0 => {}
        1 => feed(&mut door, tail)?,
        status => return Err(status_message(status)),
    }
    let mut last = StSample::default();
    match unsafe { st_swingdoor_flush(&mut door, &mut last) } {
        0 => {}
        1 => kept.push((last.t, last.y)),
        status => return Err(status_message(status)),
    }
    Ok(kept)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn walk(n: usize, seed: u64) -> (Vec<f64>, Vec<f64>) {
        let mut state = seed;
        let mut next = || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            (state >> 11) as f64 / 9007199254740992.0 - 0.5
        };
        let t: Vec<f64> = (0..n).map(|i| i as f64).collect();
        let y: Vec<f64> = (0..n).map(|_| 10.0 + next()).collect();
        (t, y)
    }

    #[test]
    fn wrappers_report_kinds_and_flat_signals() {
        let constant = vec![2.5; 100];
        let classification = classify(&constant).expect("classified");
        assert_eq!(classification.tag_type, TagType::Constant);
        assert!(classify(&[]).is_none());

        let noise = noise_sigma(&constant).expect("zero noise is measurable");
        assert_eq!(noise.sigma, 0.0);
    }

    #[test]
    fn simulation_and_recommendation_agree() {
        let (t, y) = walk(500, 7);
        let deviations = [0.1, 0.3, 1.0, 3.0];
        let sims = simulate(&t, &y, &deviations, 0.0).expect("simulated");
        assert_eq!(sims.len(), 4);
        assert!(sims[0].kept > sims[3].kept);
        let choice = recommend(&sims, 0.5, 0.0).expect("recommended");
        assert!(choice.found);
        assert!(sims[choice.index].rmse <= 0.5);
        assert!(simulate(&t[..10], &y, &deviations, 0.0).is_err());
    }

    #[test]
    fn streaming_archive_matches_the_batch_simulator() {
        let (t, y) = walk(800, 11);
        for deviation in [0.2, 0.6, 2.0] {
            for max_interval in [0.0, 25.0] {
                let sims = simulate(&t, &y, &[deviation], max_interval).expect("simulated");
                let kept = archive(&t, &y, deviation, max_interval).expect("archived");
                assert_eq!(kept.len(), sims[0].kept, "{deviation} {max_interval}");
                assert_eq!(kept.first().unwrap().0, 0.0);
                assert_eq!(kept.last().unwrap().0, 799.0);
            }
        }
    }
}
