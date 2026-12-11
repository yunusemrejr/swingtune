//! Command line of swingtune.

use std::path::PathBuf;

use clap::Parser;

use crate::analyze::DEFAULT_MAX_INTERVAL;

/// Recommend, per signal, how much detail a historian's compression may drop.
///
/// The file holds RAW readings, one row per sample: a time column and one
/// column per signal (or one row per reading with a tag column and a value
/// column). The more samples per signal, the better; at least 500 are needed
/// to judge a signal.
#[derive(Parser, Debug)]
#[command(
    name = "swingtune",
    version = concat!(env!("CARGO_PKG_VERSION"), "\nYunus Emre Vurgun & Fable 5.2"),
    after_help = "EXAMPLES:\n  swingtune raw-1s.csv                        recommend settings, open the report\n  swingtune raw-1s.csv --max-error-pct 1      hold the worst error to 1% of each signal's range\n  swingtune raw-1s.csv --export settings.csv  write the settings as a table\n  swingtune raw-1s.csv --json > result.json   results as data, nothing else on screen\n  swingtune demo                              make a sample file with a known answer and analyse it\n\nWith no arguments a window prompt asks you to drag a file in.\nExit codes: 0 ran, every signal has a setting; 1 ran, some signal has none or could not be judged; 2 could not run."
)]
pub struct Cli {
    /// The file to analyse, or the word `demo` to write and analyse a sample.
    pub input: Option<String>,

    /// Analyse only this exact tag. Repeat for several tags in file order.
    #[arg(long, value_name = "NAME")]
    pub tag: Vec<String>,

    /// How large the reconstruction error may be, in noise sigmas (the
    /// signal's own noise, measured by the tool): RMSE no larger than this
    /// many sigmas.
    #[arg(long, value_name = "SIGMAS", default_value_t = 1.0)]
    pub noise_factor: f64,

    /// Hard limit on the worst reconstruction error, in the signal's own unit.
    /// Replaces the default percent limit.
    #[arg(long, value_name = "VALUE", conflicts_with = "max_error_pct")]
    pub max_error: Option<f64>,

    /// Hard limit on the worst reconstruction error, as percent of the
    /// signal's range (1st to 99th percentile). Default: 5, or 0.1 for a
    /// signal with no measurable noise.
    #[arg(long, value_name = "PERCENT")]
    pub max_error_pct: Option<f64>,

    /// Longest time in seconds a historian may go without storing a point
    /// (its compression timeout). 0 turns the timeout off.
    #[arg(long, value_name = "SECONDS", default_value_t = DEFAULT_MAX_INTERVAL)]
    pub max_interval: f64,

    /// Write the recommended settings as a CSV table.
    #[arg(long, value_name = "PATH")]
    pub export: Option<PathBuf>,

    /// Where to write the HTML report (default: next to the input file).
    #[arg(long, value_name = "PATH")]
    pub out: Option<PathBuf>,

    /// Print the results as JSON on standard output and nothing else.
    #[arg(long)]
    pub json: bool,

    /// Do not open the report in the browser.
    #[arg(long)]
    pub no_open: bool,
}

impl Cli {
    /// The command line a guided session (no arguments) runs with.
    pub fn guided() -> Self {
        Self {
            input: None,
            tag: Vec::new(),
            noise_factor: 1.0,
            max_error: None,
            max_error_pct: None,
            max_interval: DEFAULT_MAX_INTERVAL,
            export: None,
            out: None,
            json: false,
            no_open: false,
        }
    }

    /// Checks the numbers given; each message says what was expected and what arrived.
    pub fn check(&self) -> Result<(), String> {
        let positive = |name: &str, value: f64| -> Result<(), String> {
            if value.is_finite() && value > 0.0 {
                Ok(())
            } else {
                Err(format!(
                    "{name} must be a positive number, got {value}. Try: swingtune --help"
                ))
            }
        };
        positive("--noise-factor", self.noise_factor)?;
        if let Some(v) = self.max_error {
            positive("--max-error", v)?;
        }
        if let Some(v) = self.max_error_pct {
            positive("--max-error-pct", v)?;
            if v > 100.0 {
                return Err(format!(
                    "--max-error-pct must be at most 100 (percent of the signal's range), got {v}"
                ));
            }
        }
        if !(self.max_interval.is_finite() && self.max_interval >= 0.0) {
            return Err(format!(
                "--max-interval must be 0 (off) or a number of seconds above 0, got {}",
                self.max_interval
            ));
        }
        Ok(())
    }
}
