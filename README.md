# swingtune

swingtune reads raw measurements and works out, for each signal, how much detail the plant's data archive can leave out without losing anything real.

In technical terms: historian compression tuning. It recommends a compression deadband (swinging-door deviation) for each tag from uncompressed data.

## The problem, explained simply

Someone who keeps a weather diary does not write the temperature down every second. They note it when it has changed enough to matter. A plant's data archive (a historian) works the same way: for every signal there is a setting, the deadband, that decides how big a change must be before a new value is stored. If it is too small, the archive fills up with the sensor's own jitter and searches become slow. If it is too large, real events are thrown away and can never be recovered, which is found out on the day someone needs them. Choosing the right value needs a careful look at each signal, and a plant has thousands, so almost every site leaves the factory default. swingtune measures how much each signal jitters by itself, tries the settings on your own data, and gives a recommended value per signal together with what it saves and what it costs.

## What you get

![The swingtune report for the demo file](docs/report.png)

The report opens with one sentence: how much smaller the archive becomes at the recommended settings. Below it, each signal that needs a decision has a card with the setting, what it saves and what it costs, a picture of the raw readings against what the archive would keep, and a curve of points kept against error with the recommended setting marked. A table lists every signal, and signals without a recommendation are listed with the reason.

## Try it in one minute

| System | How |
| --- | --- |
| Windows | Download the `.exe` from the [Releases page](https://github.com/yunusemrejr/swingtune/releases/latest) and double-click it. |
| macOS and Linux | `curl -fsSL https://raw.githubusercontent.com/yunusemrejr/swingtune/main/install.sh \| sh` |
| Windows, from a terminal | `irm https://raw.githubusercontent.com/yunusemrejr/swingtune/main/install.ps1 \| iex` |

The files are not code-signed. Windows SmartScreen shows "More info > Run anyway"; macOS may need `xattr -d com.apple.quarantine <file>` after a browser download.

Then run:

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

## Other tools that are close

- **Historian vendors' own tuning guides and compression tests** show what a setting does to a signal. swingtune measures each signal's noise first and proposes the setting.
- **Spreadsheets and scripts** can run a swinging-door simulation once you have chosen a deviation. swingtune chooses it for every signal, with the saving and the error.

## Build from source

```
git clone https://github.com/yunusemrejr/swingtune
cd swingtune
cargo build --release
```

You need Rust 1.82 or newer and a C and a C++ compiler.

## The family

- [tripsleuth](https://github.com/yunusemrejr/tripsleuth): after a shutdown, shows which measurements went wrong first.
- [stepdrift](https://github.com/yunusemrejr/stepdrift): finds the step of a machine cycle that is getting slower.
- [fit2st](https://github.com/yunusemrejr/fit2st): learns a formula from past data and writes it as controller code.
- [cyclejitter](https://github.com/yunusemrejr/cyclejitter): checks from a network recording whether devices talk on time.
- [stopsift](https://github.com/yunusemrejr/stopsift): counts running time, cycles and short stops from one signal.
- [taggrammar](https://github.com/yunusemrejr/taggrammar): finds misspelt signal names and matches old names to new ones.
- [trialscout](https://github.com/yunusemrejr/trialscout): suggests the next machine settings to try.
- [tagtwins](https://github.com/yunusemrejr/tagtwins): finds differently named signals that show the same sensor.
- [clockmend](https://github.com/yunusemrejr/clockmend): puts two recordings with disagreeing clocks on one clock.

All ten share one small library, [plantbench](https://github.com/yunusemrejr/plantbench): the file reader, the numerics and the report pages.

## Licence and credits

MIT: do what you want with it. Made by Yunus Emre Vurgun & Fable 5.2.
