//! Reading the input file with the shared reader and splitting it per tag.

use std::path::Path;

use plantbench::table::{self, SeriesOptions};

/// One tag's usable readings: only rows where both time and value are finite.
#[derive(Clone, Debug)]
pub struct Series {
    pub name: String,
    pub t: Vec<f64>,
    pub y: Vec<f64>,
    /// Rows of the file where this tag had no usable value.
    pub missing: usize,
}

/// Everything read from one file.
#[derive(Debug)]
pub struct Loaded {
    pub series: Vec<Series>,
    /// What the reader repaired or skipped, in its own words.
    pub notes: Vec<String>,
    pub rows: usize,
    pub first_time: f64,
    pub last_time: f64,
}

/// Reads a wide or long file of tags over time. Tags with no usable reading
/// at all are left out and named in the notes.
pub fn load(path: &Path, tags: &[String]) -> Result<Loaded, String> {
    let table = table::read_series(path, &SeriesOptions::default())
        .map_err(|error| format!("cannot read {}: {error}", path.display()))?;
    let mut notes = table.notes;
    let mut series = Vec::new();
    let mut requested: std::collections::BTreeSet<_> = tags.iter().map(String::as_str).collect();
    for column in table.series {
        if !tags.is_empty() && !requested.remove(column.name.as_str()) {
            continue;
        }
        let mut item = Series {
            name: column.name,
            t: Vec::new(),
            y: Vec::new(),
            missing: 0,
        };
        for (&time, &value) in table.time.iter().zip(&column.values) {
            if time.is_finite() && value.is_finite() {
                item.t.push(time);
                item.y.push(value);
            } else {
                item.missing += 1;
            }
        }
        if item.y.is_empty() {
            notes.push(format!("{}: no usable reading, left out", item.name));
        } else {
            series.push(item);
        }
    }
    if !requested.is_empty() {
        return Err(format!(
            "unknown --tag: {} (match spelling and case)",
            requested.into_iter().collect::<Vec<_>>().join(", ")
        ));
    }
    if series.is_empty() {
        return Err(format!(
            "expected at least one column of numbers over time in {}, found none",
            path.display()
        ));
    }
    Ok(Loaded {
        series,
        notes,
        rows: table.time.len(),
        first_time: table.time.first().copied().unwrap_or(f64::NAN),
        last_time: table.time.last().copied().unwrap_or(f64::NAN),
    })
}
