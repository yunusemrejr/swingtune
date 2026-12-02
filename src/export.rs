//! The settings table written by `--export`.

use std::path::Path;

use crate::analyze::{Analysis, Outcome, TagResult};

const HEADER: &str = "tag,type,noise_sigma,compression_deviation,exception_deviation,percent_of_span,expected_ratio,outcome";

/// A CSV field: quoted when it needs quotes, and a leading formula character
/// is defused so a spreadsheet shows the tag name instead of running it.
fn field(text: &str) -> String {
    let safe = if text.starts_with(['=', '+', '-', '@', '\t', '\r']) {
        format!("'{text}")
    } else {
        text.to_string()
    };
    if safe.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", safe.replace('"', "\"\""))
    } else {
        safe
    }
}

fn number(value: Option<f64>) -> String {
    value.map_or_else(String::new, |v| format!("{v}"))
}

fn row(t: &TagResult) -> String {
    let (deviation, exception, percent) = match t.outcome {
        Outcome::Recommended => (t.deviation, t.exception_deviation, t.percent_of_span),
        Outcome::ReportOnChange | Outcome::Constant => (Some(0.0), Some(0.0), Some(0.0)),
        Outcome::NoSetting | Outcome::Error => (None, None, None),
    };
    let outcome = match t.outcome {
        Outcome::Recommended => "recommended",
        Outcome::ReportOnChange => "report on change",
        Outcome::Constant => "constant",
        Outcome::NoSetting => "no setting meets the target",
        Outcome::Error => "cannot judge",
    };
    format!(
        "{},{},{},{},{},{},{},{}",
        field(&t.tag),
        t.kind.unwrap_or("unknown"),
        number(t.noise_sigma),
        number(deviation),
        number(exception),
        number(percent),
        number(t.ratio.filter(|_| !t.needs_attention())),
        outcome
    )
}

/// Writes one row per tag.
pub fn write(analysis: &Analysis, path: &Path) -> Result<(), String> {
    let mut text = String::from(HEADER);
    text.push('\n');
    for tag in &analysis.tags {
        text.push_str(&row(tag));
        text.push('\n');
    }
    std::fs::write(path, text).map_err(|error| {
        format!(
            "cannot write the settings table {}: {error}",
            path.display()
        )
    })
}
