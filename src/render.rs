//! The HTML report, built entirely with `plantbench::report`.
//!
//! Findings first (signals with no setting, signals that could not be judged,
//! the signals with the largest saving, then the flagged ones, then the step
//! and status signals), then the full table, the method and what could not be
//! judged, and the glossary.

use std::path::Path;

use plantbench::report::{
    Block, Cell, Chart, Finding, LineChart, LineSeries, Marker, Report, Section, Severity, Table,
    XAxis,
};
use plantbench::table::format_timestamp;

use crate::analyze::{fmt_g, Analysis, Outcome, TagResult, MIN_SAMPLES};
use crate::ffi;
use crate::input::Series;

/// What the report needs to know about the input file.
pub struct InputInfo {
    pub file_name: String,
    pub sha256_12: String,
}

/// Readings drawn in the raw-against-archive chart.
const WINDOW: usize = 400;
/// Signals with no setting that get their own finding.
const MAX_NO_SETTING: usize = 2;
/// Settings drawn beyond the recommended one in the trade-off curve.
const NEARBY_SETTINGS: usize = 6;
/// Signals with the largest saving that get their own finding.
const MAX_LARGEST: usize = 2;

/// Local time of the run; the only value allowed to differ between two runs.
fn generated_stamp() -> String {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(f64::NAN, |d| d.as_secs_f64());
    format_timestamp(now)
}

fn text(t: impl Into<String>) -> Block {
    Block::Text(t.into())
}

fn pct(value: f64) -> String {
    format!("{value:.1} %")
}

/// Value of the straight line through the kept points at time `at`.
fn reconstruct(kept: &[(f64, f64)], at: f64) -> f64 {
    let next = kept.partition_point(|p| p.0 <= at);
    if next == 0 {
        return kept[0].1;
    }
    if next >= kept.len() {
        return kept[kept.len() - 1].1;
    }
    let (t0, y0) = kept[next - 1];
    let (t1, y1) = kept[next];
    y0 + (y1 - y0) * (at - t0) / (t1 - t0)
}

/// The stretch of readings whose density of kept points is closest to the
/// whole tag's, so the picture shows what the archive does on a typical
/// stretch and not on its best or worst one. Returns the first and one past
/// the last reading index.
fn typical_window(series: &Series, kept: &[(f64, f64)]) -> (usize, usize) {
    let n = series.t.len();
    let w = WINDOW.min(n);
    let expected = kept.len() as f64 * w as f64 / n as f64;
    let mut best = (0, f64::INFINITY);
    let mut start = 0;
    while start + w <= n {
        let (t0, t1) = (series.t[start], series.t[start + w - 1]);
        let count = kept.iter().filter(|p| p.0 >= t0 && p.0 <= t1).count() as f64;
        let gap = (count - expected).abs();
        if gap < best.1 {
            best = (start, gap);
        }
        start += (w / 2).max(1);
    }
    (best.0, best.0 + w)
}

/// Raw readings against the archive over a typical stretch.
fn trace_chart(series: &Series, tag: &TagResult, max_interval: f64) -> Option<Chart> {
    let deviation = tag.deviation?;
    let kept = ffi::archive(&series.t, &series.y, deviation, max_interval).ok()?;
    if kept.len() < 2 {
        return None;
    }
    let (lo, hi) = typical_window(series, &kept);
    let (t0, t1) = (series.t[lo], series.t[hi - 1]);
    let mut kx = vec![t0];
    let mut ky = vec![reconstruct(&kept, t0)];
    for &(t, y) in kept.iter().filter(|p| p.0 > t0 && p.0 < t1) {
        kx.push(t);
        ky.push(y);
    }
    kx.push(t1);
    ky.push(reconstruct(&kept, t1));
    Some(Chart::Line(LineChart {
        title: format!(
            "{}: raw readings and the stored points joined by lines",
            tag.tag
        ),
        y_label: tag.tag.clone(),
        x_axis: XAxis::Time,
        series: vec![
            LineSeries {
                name: "Raw readings".into(),
                x: series.t[lo..hi].to_vec(),
                y: series.y[lo..hi].to_vec(),
                ..Default::default()
            },
            LineSeries {
                name: "Archive at the recommended setting".into(),
                x: kx,
                y: ky,
                emphasis: Severity::Note,
                ..Default::default()
            },
        ],
        ..Default::default()
    }))
}

/// Points kept against error for every setting tried, the chosen one marked.
fn tradeoff_chart(tag: &TagResult) -> Chart {
    let by_worst_error = tag.chosen.is_none();
    // Around a recommendation only the settings near it are drawn: further
    // out the curve is flat and the interesting bend would be squeezed away.
    let shown = tag.chosen.map_or(tag.curve.len(), |i| {
        (i + 1 + NEARBY_SETTINGS).min(tag.curve.len())
    });
    let mut points: Vec<(f64, f64)> = tag.curve[..shown]
        .iter()
        .map(|p| {
            (
                if by_worst_error { p.max_error } else { p.rmse },
                100.0 * p.kept as f64 / tag.points_read as f64,
            )
        })
        .collect();
    points.sort_by(|a, b| a.0.total_cmp(&b.0).then(b.1.total_cmp(&a.1)));
    let mut markers = Vec::new();
    let mut limit_line = Vec::new();
    if let Some(index) = tag.chosen {
        markers.push(Marker {
            x: tag.curve[index].rmse,
            label: format!("Recommended: {}", fmt_g(tag.curve[index].deviation)),
            severity: Severity::Note,
        });
    } else if let Some(limit) = tag.max_error_limit {
        // Drawn as a series as well, so the axis reaches the limit even when
        // every setting tried lies far beyond it.
        limit_line.push(LineSeries {
            name: "Error limit".into(),
            x: vec![limit, limit],
            y: vec![0.0, 100.0],
            emphasis: Severity::Warning,
            ..Default::default()
        });
    }
    Chart::Line(LineChart {
        title: format!(
            "{}: points kept against {}, {}",
            tag.tag,
            if by_worst_error {
                "worst error"
            } else {
                "RMSE"
            },
            if by_worst_error {
                "24 settings tried"
            } else {
                "the settings around the recommendation"
            }
        ),
        y_label: "Points kept, % of readings".into(),
        x_axis: XAxis::Number(
            if by_worst_error {
                "Worst error of the stored line against the raw readings"
            } else {
                "RMSE of the stored line against the raw readings"
            }
            .into(),
        ),
        series: std::iter::once(LineSeries {
            name: "Points kept".into(),
            x: points.iter().map(|p| p.0).collect(),
            y: points.iter().map(|p| p.1).collect(),
            ..Default::default()
        })
        .chain(limit_line)
        .collect(),
        markers,
        ..Default::default()
    })
}

fn limits_text(tag: &TagResult) -> String {
    match (tag.target_rmse, tag.max_error_limit) {
        (Some(rmse), Some(limit)) => format!(
            "RMSE no larger than {} and worst error no larger than {}",
            fmt_g(rmse),
            fmt_g(limit)
        ),
        (None, Some(limit)) => format!("worst error no larger than {}", fmt_g(limit)),
        _ => "the limits given".into(),
    }
}

fn recommended_finding(a: &Analysis, index: usize, lead: &str, caveat: &str) -> Finding {
    let tag = &a.tags[index];
    let deviation = tag.deviation.unwrap_or(0.0);
    let kept = tag.points_kept.unwrap_or(0);
    let mut charts = Vec::new();
    if let Some(chart) = trace_chart(&a.series[index], tag, a.parameters.max_interval) {
        charts.push(chart);
    }
    charts.push(tradeoff_chart(tag));
    let mut meaning = format!(
        "{lead}A historian stores a new point only when the value leaves a tolerance band; \
         with the band set to {dev} the archive keeps {kept} of {read} readings, and a line \
         drawn through the stored points stays within {worst} of every raw reading at worst \
         (typical gap {rmse}). The target was {limits}. Set the compression deviation to {dev} \
         and the exception deviation to {exc}, then compare a day of archive with the raw \
         trace before you rely on it.",
        dev = fmt_g(deviation),
        read = tag.points_read,
        worst = fmt_g(tag.max_error.unwrap_or(0.0)),
        rmse = fmt_g(tag.rmse.unwrap_or(0.0)),
        limits = limits_text(tag),
        exc = fmt_g(deviation / 2.0),
    );
    for flag in &tag.flags {
        meaning.push_str(&format!(" Note: {flag}."));
    }
    Finding {
        severity: Severity::Normal,
        title: format!(
            "{}: set the deviation to {} and keep {} of the readings{caveat}",
            tag.tag,
            fmt_g(deviation),
            pct(100.0 * kept as f64 / tag.points_read as f64)
        ),
        facts: vec![
            ("Noise sigma".into(), fmt_g(tag.noise_sigma.unwrap_or(0.0))),
            ("Compression deviation".into(), fmt_g(deviation)),
            ("Exception deviation".into(), fmt_g(deviation / 2.0)),
            (
                "Share of range".into(),
                pct(tag.percent_of_span.unwrap_or(0.0)),
            ),
            (
                "Points kept".into(),
                format!("{kept} of {}", tag.points_read),
            ),
            (
                "Worst error".into(),
                format!(
                    "{} ({})",
                    fmt_g(tag.max_error.unwrap_or(0.0)),
                    pct(tag.max_error_percent_of_span.unwrap_or(0.0))
                ),
            ),
        ],
        meaning,
        charts,
    }
}

fn no_setting_finding(tag: &TagResult) -> Finding {
    Finding {
        severity: Severity::Warning,
        title: format!("{}: no setting meets the target", tag.tag),
        facts: vec![
            ("Noise sigma".into(), fmt_g(tag.noise_sigma.unwrap_or(0.0))),
            ("Range".into(), fmt_g(tag.span.unwrap_or(0.0))),
            ("Target".into(), limits_text(tag)),
        ],
        meaning: format!(
            "This signal is too noisy for the error you asked to hold: {}. \
             A deadband cannot tell its real movement from the noise, so no recommendation \
             is made. Look at the sensor, its wiring and any filtering first; or accept a \
             larger error for this signal with --max-error or --max-error-pct.",
            tag.reason
                .as_deref()
                .unwrap_or("even the finest setting breaks the target")
        ),
        charts: vec![tradeoff_chart(tag)],
    }
}

fn errors_finding(a: &Analysis) -> Option<Finding> {
    let failed: Vec<&TagResult> = a
        .tags
        .iter()
        .filter(|t| t.outcome == Outcome::Error)
        .collect();
    if failed.is_empty() {
        return None;
    }
    let names: Vec<&str> = failed.iter().map(|t| t.tag.as_str()).collect();
    Some(Finding {
        severity: Severity::Warning,
        title: format!(
            "{} {} could not be judged",
            failed.len(),
            if failed.len() == 1 {
                "signal"
            } else {
                "signals"
            }
        ),
        facts: failed
            .iter()
            .take(6)
            .map(|t| (t.tag.clone(), t.reason.clone().unwrap_or_default()))
            .collect(),
        meaning: format!(
            "No setting is given for {}. The reason is listed next to each name. A signal \
             needs at least {MIN_SAMPLES} readings with times that strictly increase; send \
             a longer, raw export of the same signal.",
            names.join(", ")
        ),
        charts: Vec::new(),
    })
}

fn steps_finding(a: &Analysis) -> Option<Finding> {
    let steps: Vec<&TagResult> = a
        .tags
        .iter()
        .filter(|t| matches!(t.outcome, Outcome::ReportOnChange | Outcome::Constant))
        .collect();
    if steps.is_empty() {
        return None;
    }
    let names: Vec<&str> = steps.iter().map(|t| t.tag.as_str()).collect();
    let read: usize = steps.iter().map(|t| t.points_read).sum();
    let kept: usize = steps.iter().filter_map(|t| t.points_kept).sum();
    Some(Finding {
        severity: Severity::Normal,
        title: format!(
            "{} step, status or constant {}: store every change, no deadband",
            steps.len(),
            if steps.len() == 1 {
                "signal"
            } else {
                "signals"
            }
        ),
        facts: vec![
            ("Signals".into(), names.join(", ")),
            ("Points kept".into(), format!("{kept} of {read}")),
        ],
        meaning: "These signals hold a few values for long stretches. A deadband would only \
                  hide real changes, and reporting each change already removes the repeated \
                  readings. Set the deviation to zero and let the historian store a value \
                  whenever it changes."
            .into(),
        charts: Vec::new(),
    })
}

/// The order of the findings: no setting, could not be judged, largest saving,
/// flagged noise, quantised input, step and status signals.
fn findings(a: &Analysis) -> Vec<Finding> {
    let mut out = Vec::new();
    for t in a
        .tags
        .iter()
        .filter(|t| t.outcome == Outcome::NoSetting)
        .take(MAX_NO_SETTING)
    {
        out.push(no_setting_finding(t));
    }
    out.extend(errors_finding(a));

    let mut recommended: Vec<usize> = (0..a.tags.len())
        .filter(|&i| a.tags[i].outcome == Outcome::Recommended)
        .collect();
    recommended.sort_by_key(|&i| {
        std::cmp::Reverse(a.tags[i].points_read - a.tags[i].points_kept.unwrap_or(0))
    });
    // The flagged signals get their own findings below; the largest savings
    // are taken from the signals with plain, white noise.
    let plain = |i: usize| a.tags[i].noise_white == Some(true) && a.tags[i].grid_step.is_none();
    for &i in recommended.iter().filter(|&&i| plain(i)).take(MAX_LARGEST) {
        out.push(recommended_finding(
            a,
            i,
            "This signal gives the largest saving. ",
            "",
        ));
    }
    if let Some(&i) = recommended
        .iter()
        .find(|&&i| a.tags[i].noise_white == Some(false) && a.tags[i].grid_step.is_none())
    {
        out.push(recommended_finding(
            a,
            i,
            "The noise of this signal is not white, so the advice is less certain. ",
            " (less certain: the noise is not white)",
        ));
    }
    if let Some(&i) = recommended.iter().find(|&&i| a.tags[i].grid_step.is_some()) {
        out.push(recommended_finding(
            a,
            i,
            "This signal comes from a quantised input. ",
            " (quantised input)",
        ));
    }
    out.extend(steps_finding(a));
    out
}

fn results_section(a: &Analysis) -> Section {
    let rows = a
        .tags
        .iter()
        .map(|t| {
            let num = |v: Option<f64>, d: u8| {
                v.map_or_else(|| Cell::Text(String::new()), |x| Cell::Num(x, d))
            };
            let result = match t.outcome {
                Outcome::Recommended => Cell::Text("recommended".into()),
                Outcome::ReportOnChange => Cell::Text("store changes".into()),
                Outcome::Constant => Cell::Text("constant".into()),
                Outcome::NoSetting => {
                    Cell::Mark(Severity::Warning, "no setting meets the target".into())
                }
                Outcome::Error => Cell::Mark(Severity::Warning, "cannot judge".into()),
            };
            vec![
                Cell::Text(t.tag.clone()),
                Cell::Text(t.kind.unwrap_or("unknown").into()),
                num(t.noise_sigma, 5),
                num(t.deviation, 5),
                num(t.exception_deviation, 5),
                num(t.percent_of_span, 2),
                num(t.saving_percent, 1),
                num(t.max_error, 5),
                result,
            ]
        })
        .collect();
    Section {
        title: "Every signal".into(),
        blocks: vec![Block::Table(Table {
            headers: [
                "Signal",
                "Type",
                "Noise sigma",
                "Compression deviation",
                "Exception deviation",
                "Share of range, %",
                "Saving, %",
                "Worst error",
                "Result",
            ]
            .map(String::from)
            .to_vec(),
            rows,
        })],
    }
}

fn unsettled_section(a: &Analysis) -> Option<Section> {
    let rows: Vec<Vec<Cell>> = a
        .tags
        .iter()
        .filter(|t| t.needs_attention())
        .map(|t| {
            vec![
                Cell::Text(t.tag.clone()),
                Cell::Text(t.reason.clone().unwrap_or_default()),
            ]
        })
        .collect();
    if rows.is_empty() {
        return None;
    }
    Some(Section {
        title: "Signals without a recommendation".into(),
        blocks: vec![Block::Table(Table {
            headers: vec!["Signal".into(), "Why".into()],
            rows,
        })],
    })
}

fn method_section(a: &Analysis) -> Section {
    let p = &a.parameters;
    let limit = match (p.max_error, p.max_error_pct) {
        (Some(v), _) => format!("{} (in the signal's unit)", fmt_g(v)),
        (None, Some(v)) => format!("{v} % of the range"),
        (None, None) => format!(
            "{} % of the range ({} % when no noise is measurable)",
            p.default_max_error_pct, p.noiseless_max_error_pct
        ),
    };
    Section {
        title: "How this was worked out".into(),
        blocks: vec![
            text(
                "Each signal was sorted into constant, step or status, or analog. For an analog \
                 signal the noise was measured from the jitter between neighbouring readings, \
                 which a slow real movement does not disturb. Then the archive of a historian \
                 was simulated for 24 deviations from a quarter of that noise to 30 times it: \
                 a deadband of half the deviation, followed by swinging-door compression. For \
                 each deviation the stored points were joined by straight lines and compared \
                 with every raw reading. The largest deviation that met the target is the \
                 recommendation.",
            ),
            Block::Facts(vec![
                (
                    "Noise factor".into(),
                    format!("RMSE of at most {} sigma", p.noise_factor),
                ),
                ("Worst error limit".into(), limit),
                (
                    "Compression timeout".into(),
                    if p.max_interval > 0.0 {
                        format!("{} s", fmt_g(p.max_interval))
                    } else {
                        "off".into()
                    },
                ),
                (
                    "Deviations tried".into(),
                    format!("{} per signal", p.grid_points),
                ),
                ("Fewest readings".into(), p.min_samples.to_string()),
            ]),
        ],
    }
}

fn caveats_section(a: &Analysis) -> Section {
    let mut blocks = Vec::new();
    for n in &a.notes {
        blocks.push(text(n.clone()));
    }
    blocks.push(text(
        "The advice is only as good as the readings it saw: it needs the raw, uncompressed \
         export of each signal, and a stretch that includes the plant running as usual. Noise \
         can change with the season, the load or a failing sensor; run it again on a newer \
         export now and then.",
    ));
    Section {
        title: "What this report could not judge".into(),
        blocks,
    }
}

fn add_glossary(r: Report) -> Report {
    r.glossary("deadband", "A band around the last stored value; a new reading inside it is not stored. Historians call its half-width the exception deviation.")
        .glossary("exception deviation", "The deadband half-width, set to half of the compression deviation, as is usual.")
        .glossary("compression deviation", "How far the stored straight line may stray from a raw reading before the historian stores another point.")
        .glossary("swinging door", "A way to store fewer points: keep a reading only when a straight line from the last stored point can no longer stay within the compression deviation of every reading since.")
        .glossary("noise sigma", "The typical size of the random jitter on a signal, one standard deviation, measured here from neighbouring readings.")
        .glossary("RMSE", "Root mean square error: the typical gap between the raw readings and the line drawn through the stored points.")
        .glossary("worst error", "The largest gap between any raw reading and that line.")
        .glossary("range", "The span from the 1st to the 99th percentile of the readings, so a single spike does not stretch it.")
        .glossary("quantised", "Read through a converter with fixed steps, so values sit on a grid.")
        .glossary("white noise", "Jitter that is independent from one reading to the next. Slow, drifting noise is not white.")
        .glossary("compression timeout", "The longest time a historian goes without storing a point, even when the signal is flat.")
}

/// Builds the report structure from an analysis.
pub fn build(a: &Analysis, input: &InputInfo) -> Report {
    let period = format!(
        "{} to {}",
        format_timestamp(a.input.first_time),
        format_timestamp(a.input.last_time)
    );
    let severity = if a.attention {
        Severity::Warning
    } else {
        Severity::Normal
    };
    let mut r = Report::new("swingtune", env!("CARGO_PKG_VERSION"))
        .title(&format!("Compression settings for {}", input.file_name))
        .meta("Input", &input.file_name)
        .meta("Period", &period)
        .meta("Rows", &a.input.rows.to_string())
        .meta("Generated", &generated_stamp())
        .meta(
            "SHA-256",
            if input.sha256_12.is_empty() {
                "not available"
            } else {
                &input.sha256_12
            },
        )
        .verdict(severity, &a.verdict);
    if a.totals.tags_with_setting > 0 {
        r = r.check(&format!("Compare worst reconstruction errors with the engineering limits for all {} recommended settings.", a.totals.tags_with_setting))
            .check("Replay a separate recording that includes startup and fast transients.");
    }
    let unresolved = a.tags.len().saturating_sub(a.totals.tags_with_setting);
    if unresolved > 0 {
        r = r.check(&format!("Review the signals left without settings ({unresolved}) before estimating archive savings."));
    }
    for finding in findings(a) {
        r = r.finding(finding);
    }
    r = r.section(results_section(a));
    if let Some(section) = unsettled_section(a) {
        r = r.section(section);
    }
    r = r.section(method_section(a)).section(caveats_section(a));
    add_glossary(r)
}

pub fn write_report(a: &Analysis, input: &InputInfo, out: &Path) -> Result<(), String> {
    build(a, input)
        .write(out)
        .map_err(|e| format!("cannot write {}: {e}", out.display()))
}
