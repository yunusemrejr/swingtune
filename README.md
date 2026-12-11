# swingtune

Tune historian compression against raw readings. Compare how many samples each setting keeps with the error it introduces when reconstructing the signal.

<picture>
  <source media="(max-width: 600px)" srcset="docs/overview-mobile.svg">
  <img src="docs/overview.svg" alt="Synthetic demo. The recommended settings keep 3,150 temperature and 3,071 flow readings.">
</picture>

[**Demo HTML**](https://github.com/yunusemrejr/swingtune/raw/refs/heads/main/docs/demo.html) · [Shift summary](docs/shift-summary.txt)

[Quick start](#quick-start) · [Demo findings](#demo-findings) · [Report](#what-you-get) · [Input and options](#use-it-on-your-own-data) · [Method](#how-it-works) · [Limitations](#what-it-cannot-do) · [Tests](https://github.com/yunusemrejr/swingtune/actions/workflows/ci.yml)

## Quick start

**From source · 0.3.0**  Use Rust 1.85+ with C and C++ compilers. Run the demo in a fresh folder. All analysis stays on your machine.

```sh
cargo install --git https://github.com/yunusemrejr/swingtune --locked
swingtune demo --tag temp1 --tag flow1 --export settings.csv --no-open
```

The tool returns exit code `1` when it finds something to review. A run error returns `2`.

Limit the run to the tags under review. An unknown name stops the run. Omit `--tag` to compare the entire recording. The retained point count is a proxy for storage, and actual disk use depends on the historian.

<details>
<summary>Ready-made binaries for Windows, macOS and Linux</summary>

[Download a release](https://github.com/yunusemrejr/swingtune/releases/latest) and verify the file against `SHA256SUMS`. The binaries are unsigned. Build from source for the 0.3.0 report features if the latest binary is older. With 0.1.0, start with `swingtune demo`.

| Platform | Builds | Installer |
| --- | --- | --- |
| Windows | x64, ARM64 | [PowerShell](install.ps1) |
| macOS | Intel, Apple Silicon | [Shell](install.sh) |
| Linux | x64, ARM64, ARMv7 | [Shell](install.sh) |

The installers fetch the latest published release and check its checksum. Set `PLANTBENCH_ARCH` to choose a supported architecture explicitly.

</details>

## Demo findings

### What does the smaller archive cost?

Both tags start with 14,400 readings. The proposed settings keep almost the same number of points, but the largest reconstruction errors differ.

| Tag | Kept | Worst error |
| --- | ---: | ---: |
| `temp1` | 3,150 | 0.5715 |
| `flow1` | 3,071 | 0.1935 |

Together the two tags keep 6,221 of 28,800 readings. Check each worst error against the tolerance in that tag’s own units. Repeat the comparison on a recording that includes a startup or a rapid change.

## What you get

![The swingtune report for the demo file](docs/report.png)

Save **Demo HTML** as a file and open it in a browser. **Report index** jumps to the evidence. Under a line or scatter plot, **Inspect values** shows the extremes and counts missing samples. **Save table as CSV** exports the displayed rows.

Use **Save summary** for a plain-text handover. It includes a blank review checklist. To keep your marks, print with **Review checklist** open.

<details>
<summary>Reproduce the standard demo and inspect its results</summary>

Run the default demo in a fresh directory.

```
swingtune demo
```

The program writes `swingtune-demo.csv` into the current folder, analyses it and opens the report. The file is made up: 12 signals, 4 hours at one reading per second (14,400 rows). Five signals (`temp1`, `temp2`, `flow1`, `flow2`, `level`) carry white noise of a known size, `saw` is a sawtooth with a little noise, `step` is a setpoint that steps twice, `pump_on` is an on/off status, `constant` never moves, `quantised` is a 12-bit input, `coloured` has slow drifting noise, and `noisy` is almost pure noise. swingtune should find the noise sizes, recommend about twice the noise as the deviation for the white-noise signals, call `step`, `pump_on` and `constant` by their kind, find the 0.01 grid of `quantised`, warn that `coloured` is not white noise, and say that no setting works for `noisy`. It prints this:

```
The recommended settings keep 16.1 % of the readings (6.2 times smaller) across 11 of 12 signals; 1 has no setting that meets the target.

Tag        Type                   Deviation  % of range    Points kept   Saving  Worst error
temp1      analog                    0.2965      1.05 %  3150 of 14400   78.1 %       0.5715
temp2      analog                    0.1617      1.99 %  2974 of 14400   79.3 %       0.3005
flow1      analog                    0.1199      1.97 %  3071 of 14400   78.7 %       0.1935
flow2      analog                    0.2034      2.01 %  2790 of 14400   80.6 %       0.4053
level      analog                    0.1010      1.67 %  3039 of 14400   78.9 %       0.1871
saw        analog                   0.02302      0.23 %  9123 of 14400   36.6 %       0.1038
step       discrete/step  0 (store changes)         0 %     3 of 14400  100.0 %            0
pump_on    discrete/step  0 (store changes)         0 %     8 of 14400   99.9 %            0
constant   constant             none needed                 1 of 14400  100.0 %            0
quantised  analog                   0.02771      0.07 %   146 of 14400   99.0 %      0.04280
coloured   analog                   0.04627      0.36 %  1244 of 14400   91.4 %      0.08294
noisy      analog  no setting meets the target
```

</details>

## Use it on your own data

Export the RAW readings of the signals you care about from the historian, with no compression applied, as a CSV file: one time column and one column per signal, or one row per reading with a tag column and a value column. One reading per second or per few seconds over a few hours to a few days is a good start. A signal needs at least 500 readings.

```
time,TT-101,FT-204
2026-03-02 06:00:00,72.14,10.03
2026-03-02 06:00:01,72.09,10.11
```

Run `swingtune export.csv`, or drag the file onto the program. The report is written next to the file as `export.swingtune.html`.

| Option | What it does |
| --- | --- |
| `--noise-factor 1.0` | The stored line may be off by this many noise sigmas (RMSE). Smaller keeps more points. |
| `--max-error-pct 5` | Hard limit on the worst error, as percent of the signal's range. Default 5 (0.1 for a signal with no measurable noise). |
| `--max-error 0.5` | The same limit in the signal's own unit. Replaces the percent limit. |
| `--max-interval 3600` | The historian's longest time between stored points, in seconds. 0 turns it off. |
| `--export settings.csv` | Write the settings as a table. |
| `--out report.html` | Where to write the report. |
| `--tag NAME` | Select one exact name. Repeat for more signals. Results follow file order. |
| `--json` | Print the results as JSON and nothing else. |
| `--no-open` | Do not open the browser. |

Exit codes: 0 every signal has a setting, 1 some signal has none or could not be judged, 2 the tool could not run.

## How to read the result

- **Compression deviation** is the setting to type into the historian. **Exception deviation** is half of it, the usual pairing.
- **Share of range** puts the setting in proportion to how far the signal moves (1st to 99th percentile).
- **Points kept** and **saving** are counted on your own data by simulating the archive.
- **Worst error** is the largest gap between a raw reading and the line through the stored points; a typical gap is smaller.
- A signal with a **step, status or constant** type should store every change with zero deadband.
- **No setting meets the target** means the signal is too noisy for the error you asked for. Look at the sensor first.

Before you change a live setting, compare a day of archive against the raw trace.

## How it works

swingtune sorts each signal into constant, step or status (at most 12 values, or values on a coarse grid), or analog. For an analog signal it measures the noise from the differences between neighbouring readings, using the median so that real movement and spikes do not count. It tries 24 deviations from a quarter of that noise to 30 times it. For each one it simulates a historian: a deadband of half the deviation, then swinging-door compression, which stores a point only when a straight line can no longer stay within the deviation of every reading since the last stored point. It joins the stored points with straight lines, compares them with every raw reading, and recommends the largest deviation whose error is within the target. The exact steps are in [docs/how-it-works.md](docs/how-it-works.md).

## What it cannot do

- It judges noise from the readings you give it. Noise that changes with load or season needs a new run on newer data.
- If a signal moves fast compared with its noise, the noise estimate is less certain; the report says so when its two estimators disagree.
- It models the deadband and swinging-door pair. A historian with another compression method, or per-point extras, will behave a little differently.
- The default limits (RMSE of one sigma, worst error of 5 % of range) are a starting point, not a rule of your plant. Tighten them for signals that feed quality or safety decisions.
- It does not change anything in a historian. You type the values in yourself.

## Can I trust it?

It runs offline and sends nothing anywhere. It never writes to plant equipment and only reads the file you give it. The same input gives the same output (the JSON is byte-identical between runs). Release files carry SHA-256 checksums and build provenance. The code is small enough to read: a Rust application in `src/`, the C compression kernel in `core/` and the C++ analysis in `ml/`. The tests include a planted-answer demo (`cargo test`), a property test of the swinging-door guarantee on random signals, and memory-safety checks of the C and C++ code (`ci/sanitize.sh`). Not tested: real plant data from your site, and historians' own compression behaviour. Reports of wrong results are welcome as issues.

## Related software

- **Historian vendors' own tuning guides and compression tests** show what a setting does to a signal. swingtune measures each signal's noise first and proposes the setting.
- **Spreadsheets and scripts** can run a swinging-door simulation once you have chosen a deviation. swingtune chooses it for every signal, with the saving and the error.

## Build from source

```
git clone https://github.com/yunusemrejr/swingtune
cd swingtune
cargo build --release --locked
```

You need Rust 1.85 or newer and a C and a C++ compiler.

## Continue with Plantbench

- [tagtwins](https://github.com/yunusemrejr/tagtwins) · Check which signals carry the same values.
- [clockmend](https://github.com/yunusemrejr/clockmend) · Align recordings before comparing timestamps.
- [All ten tools](https://github.com/yunusemrejr/plantbench#the-tools) · Choose a tool by the data you have.

## Licence and credits

MIT: do what you want with it. Made by Yunus Emre Vurgun & Fable 5.2.
