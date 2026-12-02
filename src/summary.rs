//! The terminal text: the verdict sentence, then one row per tag.

use crate::analyze::{fmt_g, Analysis, Outcome, TagResult};

/// The cells of one tag's row, in column order.
fn cells(t: &TagResult) -> [String; 7] {
    let kept = t
        .points_kept
        .map_or_else(String::new, |k| format!("{k} of {}", t.points_read));
    let saving = t
        .saving_percent
        .map_or_else(String::new, |s| format!("{s:.1} %"));
    let kind = t.kind.unwrap_or("unknown").to_string();
    match t.outcome {
        Outcome::Recommended => [
            t.tag.clone(),
            kind,
            fmt_g(t.deviation.unwrap_or(0.0)),
            format!("{:.2} %", t.percent_of_span.unwrap_or(0.0)),
            kept,
            saving,
            fmt_g(t.max_error.unwrap_or(0.0)),
        ],
        Outcome::ReportOnChange => [
            t.tag.clone(),
            kind,
            "0 (store changes)".into(),
            "0 %".into(),
            kept,
            saving,
            "0".into(),
        ],
        Outcome::Constant => [
            t.tag.clone(),
            kind,
            "none needed".into(),
            String::new(),
            kept,
            saving,
            "0".into(),
        ],
        Outcome::NoSetting | Outcome::Error => [
            t.tag.clone(),
            kind,
            String::new(),
            String::new(),
            String::new(),
            String::new(),
            String::new(),
        ],
    }
}

/// The sentence that stands in for the numbers of a tag without a setting.
fn without_setting(t: &TagResult) -> Option<&'static str> {
    match t.outcome {
        Outcome::NoSetting => Some("no setting meets the target"),
        Outcome::Error => Some("cannot be judged"),
        _ => None,
    }
}

pub fn terminal(a: &Analysis) -> String {
    let headers = [
        "Tag",
        "Type",
        "Deviation",
        "% of range",
        "Points kept",
        "Saving",
        "Worst error",
    ];
    let rows: Vec<[String; 7]> = a.tags.iter().map(cells).collect();
    let mut widths = headers.map(str::len);
    for (row, tag) in rows.iter().zip(&a.tags) {
        let columns = if without_setting(tag).is_some() { 2 } else { 7 };
        for (w, cell) in widths.iter_mut().zip(row).take(columns) {
            *w = (*w).max(cell.chars().count());
        }
    }
    let line = |row: &[String]| -> String {
        let mut text = String::new();
        for (i, cell) in row.iter().enumerate() {
            let pad = widths[i].saturating_sub(cell.chars().count());
            if i < 2 {
                text.push_str(cell);
                text.push_str(&" ".repeat(pad + 2));
            } else {
                text.push_str(&" ".repeat(pad));
                text.push_str(cell);
                text.push_str("  ");
            }
        }
        format!("{}\n", text.trim_end())
    };
    let mut out = format!("{}\n\n", a.verdict);
    out.push_str(&line(&headers.map(String::from)));
    for (row, tag) in rows.iter().zip(&a.tags) {
        match without_setting(tag) {
            Some(message) => out.push_str(&format!(
                "{}  {message}\n",
                line(&row[..2]).trim_end_matches('\n')
            )),
            None => out.push_str(&line(row)),
        }
    }
    let mut details = String::new();
    for t in &a.tags {
        if let Some(reason) = &t.reason {
            details.push_str(&format!("  {}: {reason}\n", t.tag));
        }
        for flag in &t.flags {
            details.push_str(&format!("  {}: {flag}\n", t.tag));
        }
    }
    if !details.is_empty() {
        out.push_str("\nNotes\n");
        out.push_str(&details);
    }
    for n in &a.notes {
        out.push_str(&format!("  Note: {n}\n"));
    }
    out
}
