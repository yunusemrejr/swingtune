//! The analysis: classify each tag, measure its noise, simulate the archive on
//! a grid of compression deviations and recommend the largest one that meets
//! the target. Every kernel call goes through `crate::ffi`.

use serde::Serialize;

use crate::ffi::{
    self, Classification, Noise, SimPoint,
    TagType::{Analog, Constant, Discrete},
};
use crate::input::{Loaded, Series};

/// A tag needs at least this many readings to be judged.
pub const MIN_SAMPLES: usize = 500;
/// A tag whose values sit on a grid of at most this many levels is a step or
/// status tag, not an analog one.
pub const COARSE_LEVELS: usize = 64;
/// Default hard limit on the worst error, percent of the tag's range.
pub const DEFAULT_MAX_ERROR_PCT: f64 = 5.0;
/// Default hard limit for a tag with no measurable noise.
pub const NOISELESS_MAX_ERROR_PCT: f64 = 0.1;
/// Default compression timeout in seconds.
pub const DEFAULT_MAX_INTERVAL: f64 = 3600.0;

/// What the user asked for.
#[derive(Clone, Debug)]
pub struct Options {
    pub noise_factor: f64,
    pub max_error: Option<f64>,
    pub max_error_pct: Option<f64>,
    pub max_interval: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    /// A compression deviation was recommended.
    Recommended,
    /// Step, status or on/off tag: store every change, no deadband.
    ReportOnChange,
    /// The value never changes.
    Constant,
    /// Even the finest setting breaks the target.
    NoSetting,
    /// The tag could not be judged; `reason` says why.
    Error,
}

/// The result for one tag.
#[derive(Clone, Debug, Serialize)]
pub struct TagResult {
    pub tag: String,
    #[serde(rename = "type")]
    pub kind: Option<&'static str>,
    pub outcome: Outcome,
    pub samples: usize,
    pub missing: usize,
    pub noise_sigma: Option<f64>,
    pub noise_white: Option<bool>,
    pub grid_step: Option<f64>,
    pub span: Option<f64>,
    pub deviation: Option<f64>,
    pub exception_deviation: Option<f64>,
    pub percent_of_span: Option<f64>,
    pub points_read: usize,
    pub points_kept: Option<usize>,
    pub ratio: Option<f64>,
    pub saving_percent: Option<f64>,
    pub rmse: Option<f64>,
    pub max_error: Option<f64>,
    pub max_error_percent_of_span: Option<f64>,
    pub target_rmse: Option<f64>,
    pub max_error_limit: Option<f64>,
    pub flags: Vec<String>,
    pub reason: Option<String>,
    /// The simulated archive at every grid deviation (for the report).
    #[serde(skip)]
    pub curve: Vec<SimPoint>,
    /// Index into `curve` of the recommendation.
    #[serde(skip)]
    pub chosen: Option<usize>,
}

impl TagResult {
    fn new(series: &Series) -> Self {
        Self {
            tag: series.name.clone(),
            kind: None,
            outcome: Outcome::Error,
            samples: series.y.len(),
            missing: series.missing,
            noise_sigma: None,
            noise_white: None,
            grid_step: None,
            span: None,
            deviation: None,
            exception_deviation: None,
            percent_of_span: None,
            points_read: series.y.len(),
            points_kept: None,
            ratio: None,
            saving_percent: None,
            rmse: None,
            max_error: None,
            max_error_percent_of_span: None,
            target_rmse: None,
            max_error_limit: None,
            flags: Vec::new(),
            reason: None,
            curve: Vec::new(),
            chosen: None,
        }
    }

    /// True when the tag needs a person to look at it.
    pub fn needs_attention(&self) -> bool {
        matches!(self.outcome, Outcome::NoSetting | Outcome::Error)
    }

    fn set_kept(&mut self, kept: usize) {
        self.points_kept = Some(kept);
        self.ratio = Some(self.points_read as f64 / kept as f64);
        self.saving_percent = Some(100.0 * (1.0 - kept as f64 / self.points_read as f64));
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct Parameters {
    pub noise_factor: f64,
    pub max_error: Option<f64>,
    pub max_error_pct: Option<f64>,
    pub default_max_error_pct: f64,
    pub noiseless_max_error_pct: f64,
    pub max_interval: f64,
    pub min_samples: usize,
    pub grid_points: usize,
    pub grid_low_sigmas: f64,
    pub grid_high_sigmas: f64,
}

#[derive(Clone, Debug, Serialize)]
pub struct InputSummary {
    pub rows: usize,
    pub tags: usize,
    pub first_time: f64,
    pub last_time: f64,
}

/// Archive sizes over the tags that have a setting.
#[derive(Clone, Debug, Serialize)]
pub struct Totals {
    pub tags_with_setting: usize,
    pub points_read: usize,
    pub points_kept: usize,
    pub ratio: Option<f64>,
    pub saving_percent: Option<f64>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Analysis {
    pub verdict: String,
    pub attention: bool,
    pub input: InputSummary,
    pub parameters: Parameters,
    pub totals: Totals,
    pub tags: Vec<TagResult>,
    pub notes: Vec<String>,
    #[serde(skip)]
    pub series: Vec<Series>,
}

/// Four significant figures, no exponent, for engineering values in text.
pub fn fmt_g(value: f64) -> String {
    if value == 0.0 || !value.is_finite() {
        return format!("{value}");
    }
    let magnitude = value.abs().log10().floor() as i32;
    let decimals = (3 - magnitude).clamp(0, 8) as usize;
    format!("{value:.decimals$}")
}

/// Range of the tag: 1st to 99th percentile, or the full range when those
/// coincide. Zero only for a constant tag.
fn span_of(y: &[f64]) -> f64 {
    let mut sorted = y.to_vec();
    sorted.sort_by(f64::total_cmp);
    let last = sorted.len() - 1;
    let span = sorted[last * 99 / 100] - sorted[last / 100];
    if span > 0.0 {
        span
    } else {
        sorted[last] - sorted[0]
    }
}

/// Readings a report-on-change archive stores: the first, then every change.
fn changes_kept(y: &[f64]) -> usize {
    1 + y.windows(2).filter(|w| w[0] != w[1]).count()
}

fn judge(series: &Series, options: &Options) -> TagResult {
    let mut result = TagResult::new(series);
    if let Err(reason) = judge_into(series, options, &mut result) {
        result.outcome = Outcome::Error;
        result.reason = Some(reason);
    }
    result
}

fn judge_into(series: &Series, options: &Options, r: &mut TagResult) -> Result<(), String> {
    let (t, y) = (&series.t, &series.y);
    if t.len() != y.len() {
        return Err(format!(
            "expected as many times as values, got {} and {}",
            t.len(),
            y.len()
        ));
    }
    if let Some(i) = t
        .windows(2)
        .position(|w| w[1].partial_cmp(&w[0]) != Some(std::cmp::Ordering::Greater))
    {
        return Err(format!(
            "timestamps must strictly increase within a tag; reading {} does not come after reading {}",
            i + 2,
            i + 1
        ));
    }
    if y.len() < MIN_SAMPLES {
        return Err(format!(
            "only {} readings; at least {MIN_SAMPLES} are needed to judge a tag",
            y.len()
        ));
    }
    let class: Classification = ffi::classify(y).ok_or("no usable readings")?;
    r.kind = Some(class.tag_type.label());
    r.grid_step = class.grid_step;
    if class.tag_type == Constant {
        r.outcome = Outcome::Constant;
        r.set_kept(1);
        return Ok(());
    }
    let coarse = class.grid_step.is_some() && class.levels <= COARSE_LEVELS;
    if class.tag_type == Discrete || coarse {
        r.kind = Some(Discrete.label());
        r.outcome = Outcome::ReportOnChange;
        r.set_kept(changes_kept(y));
        return Ok(());
    }
    debug_assert_eq!(class.tag_type, Analog);

    let noise: Noise = ffi::noise_sigma(y).ok_or("the noise could not be estimated")?;
    r.noise_sigma = Some(noise.sigma);
    r.noise_white = Some(noise.white);
    if !noise.white {
        r.flags.push(
            "the two noise estimates differ by more than 2 times, so the noise is not white (it drifts or comes in waves); the larger estimate is used and the advice is less certain"
                .into(),
        );
    }
    if let Some(step) = class.grid_step {
        r.flags.push(format!(
            "values sit on a grid of {} ({} levels), a quantised input; the grid adds noise of about {}",
            fmt_g(step),
            class.levels,
            fmt_g(step / 12f64.sqrt())
        ));
    }
    let span = span_of(y);
    r.span = Some(span);
    let (floor, grid) = ffi::deviation_grid(class, noise, span)?;
    let curve = ffi::simulate(t, y, &grid, options.max_interval)?;

    let noiseless = floor == 0.0;
    let target_rmse = if noiseless {
        r.flags.push(
            "no measurable noise: the deviations tried run from 0.001 % to 5 % of the range and only the error limit judges them"
                .into(),
        );
        0.0
    } else {
        options.noise_factor * floor
    };
    let limit = options.max_error.unwrap_or_else(|| {
        let pct = options.max_error_pct.unwrap_or(if noiseless {
            NOISELESS_MAX_ERROR_PCT
        } else {
            DEFAULT_MAX_ERROR_PCT
        });
        span * pct / 100.0
    });
    r.target_rmse = (target_rmse > 0.0).then_some(target_rmse);
    r.max_error_limit = Some(limit);

    let choice = ffi::recommend(&curve, target_rmse, limit)?;
    if choice.found {
        let point = *curve
            .get(choice.index)
            .ok_or("the recommendation points outside the simulation")?;
        r.outcome = Outcome::Recommended;
        r.deviation = Some(point.deviation);
        r.exception_deviation = Some(point.deviation / 2.0);
        r.percent_of_span = Some(100.0 * point.deviation / span);
        r.rmse = Some(point.rmse);
        r.max_error = Some(point.max_error);
        r.max_error_percent_of_span = Some(100.0 * point.max_error / span);
        r.set_kept(point.kept);
        r.chosen = Some(choice.index);
    } else {
        let first = curve[0];
        let mut broken = Vec::new();
        if target_rmse > 0.0 && first.rmse > target_rmse {
            broken.push(format!(
                "an RMSE of {} against the target {}",
                fmt_g(first.rmse),
                fmt_g(target_rmse)
            ));
        }
        if first.max_error > limit {
            broken.push(format!(
                "a worst error of {} against the limit {}",
                fmt_g(first.max_error),
                fmt_g(limit)
            ));
        }
        r.outcome = Outcome::NoSetting;
        r.reason = Some(format!(
            "even the finest setting tried ({}) leaves {}",
            fmt_g(first.deviation),
            broken.join(" and ")
        ));
    }
    r.curve = curve;
    Ok(())
}

fn verdict(tags: &[TagResult], totals: &Totals) -> (String, bool) {
    let n = tags.len();
    let none = tags
        .iter()
        .filter(|t| t.outcome == Outcome::NoSetting)
        .count();
    let failed = tags.iter().filter(|t| t.outcome == Outcome::Error).count();
    let plural = |k: usize| if k == 1 { "signal" } else { "signals" };
    let mut text = match totals.ratio {
        Some(ratio) => format!(
            "The recommended settings keep {:.1} % of the readings ({:.1} times smaller) across {} of {} {}",
            100.0 * totals.points_kept as f64 / totals.points_read as f64,
            ratio,
            totals.tags_with_setting,
            n,
            plural(n)
        ),
        None => format!("No setting could be recommended for any of the {n} {}", plural(n)),
    };
    let mut rest = Vec::new();
    if none > 0 {
        rest.push(format!(
            "{none} {} no setting that meets the target",
            if none == 1 { "has" } else { "have" }
        ));
    }
    if failed > 0 {
        rest.push(format!("{failed} could not be judged"));
    }
    if !rest.is_empty() {
        text.push_str("; ");
        text.push_str(&rest.join(" and "));
    }
    text.push('.');
    (text, none + failed > 0)
}

/// Judges every tag and sums up the archive.
pub fn analyze(loaded: Loaded, options: &Options) -> Analysis {
    let tags: Vec<TagResult> = loaded.series.iter().map(|s| judge(s, options)).collect();
    let covered = tags.iter().filter(|t| !t.needs_attention());
    let (mut count, mut read, mut kept) = (0, 0, 0);
    for t in covered {
        count += 1;
        read += t.points_read;
        kept += t.points_kept.unwrap_or(0);
    }
    let totals = Totals {
        tags_with_setting: count,
        points_read: read,
        points_kept: kept,
        ratio: (kept > 0).then(|| read as f64 / kept as f64),
        saving_percent: (read > 0).then(|| 100.0 * (1.0 - kept as f64 / read as f64)),
    };
    let (verdict, attention) = verdict(&tags, &totals);
    Analysis {
        verdict,
        attention,
        input: InputSummary {
            rows: loaded.rows,
            tags: tags.len(),
            first_time: loaded.first_time,
            last_time: loaded.last_time,
        },
        parameters: Parameters {
            noise_factor: options.noise_factor,
            max_error: options.max_error,
            max_error_pct: options.max_error_pct,
            default_max_error_pct: DEFAULT_MAX_ERROR_PCT,
            noiseless_max_error_pct: NOISELESS_MAX_ERROR_PCT,
            max_interval: options.max_interval,
            min_samples: MIN_SAMPLES,
            grid_points: 24,
            grid_low_sigmas: 0.25,
            grid_high_sigmas: 30.0,
        },
        totals,
        tags,
        notes: loaded.notes,
        series: loaded.series,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn options() -> Options {
        Options {
            noise_factor: 1.0,
            max_error: None,
            max_error_pct: None,
            max_interval: 3600.0,
        }
    }

    fn series(t: Vec<f64>, y: Vec<f64>) -> Series {
        Series {
            name: "tag".into(),
            t,
            y,
            missing: 0,
        }
    }

    #[test]
    fn repeated_or_backward_timestamps_are_an_error_for_the_tag() {
        let mut t: Vec<f64> = (0..600).map(f64::from).collect();
        let y: Vec<f64> = (0..600).map(|i| f64::from(i % 7)).collect();
        t[300] = t[299];
        let result = judge(&series(t, y), &options());
        assert_eq!(result.outcome, Outcome::Error);
        let reason = result.reason.unwrap();
        assert!(
            reason.contains("strictly increase") && reason.contains("301"),
            "{reason}"
        );
    }

    #[test]
    fn a_short_tag_is_too_short_to_judge_even_with_few_values() {
        let t: Vec<f64> = (0..499).map(f64::from).collect();
        let result = judge(&series(t.clone(), vec![1.0; 499]), &options());
        assert_eq!(result.outcome, Outcome::Error);
        assert!(result.reason.unwrap().contains("at least 500"));
    }

    #[test]
    fn a_noiseless_ramp_measures_zero_noise_and_stays_within_the_limit() {
        let t: Vec<f64> = (0..2000).map(f64::from).collect();
        let y: Vec<f64> = t.iter().map(|x| 0.01 * x).collect();
        let result = judge(&series(t, y), &options());
        assert_eq!(result.outcome, Outcome::Recommended);
        assert_eq!(result.noise_sigma, Some(0.0));
        assert!(result.flags.iter().any(|f| f.contains("grid of")));
        assert!(result.max_error.unwrap() <= result.max_error_limit.unwrap() + 1e-12);
        assert!(result.points_kept.unwrap() < 20);
    }

    #[test]
    fn fmt_g_keeps_four_figures() {
        assert_eq!(fmt_g(0.0123456), "0.01235");
        assert_eq!(fmt_g(123.456), "123.5");
        assert_eq!(fmt_g(12345.6), "12346");
    }
}
