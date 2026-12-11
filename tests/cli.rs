//! End-to-end tests: the built binary on the seeded demo and on bad input.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use serde_json::Value;

/// A fresh empty folder for one test; the demo is written into the current folder.
fn workdir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("swingtune-test-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn run(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_swingtune"))
        .current_dir(dir)
        .args(args)
        .output()
        .expect("run swingtune")
}

fn demo_json(dir: &Path, extra: &[&str]) -> Vec<Value> {
    let mut args = vec!["demo", "--json", "--no-open"];
    args.extend_from_slice(extra);
    let out = run(dir, &args);
    assert!(
        out.status.code() == Some(0) || out.status.code() == Some(1),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let data: Value = serde_json::from_slice(&out.stdout).expect("JSON");
    data["tags"].as_array().unwrap().clone()
}

fn tag<'a>(rows: &'a [Value], name: &str) -> &'a Value {
    rows.iter().find(|r| r["tag"] == name).unwrap()
}

#[test]
fn demo_finds_every_planted_case() {
    let dir = workdir("planted");
    let rows = demo_json(&dir, &[]);
    assert_eq!(rows.len(), 12);
    // Planted white-noise sigmas (src/demo.rs). A swinging door at twice the
    // sigma leaves an RMSE just under one sigma, so the deviation is 2 sigma.
    for (name, sigma) in [
        ("temp1", 0.15),
        ("temp2", 0.08),
        ("flow1", 0.06),
        ("flow2", 0.10),
        ("level", 0.05),
        ("saw", 0.04),
    ] {
        let row = tag(&rows, name);
        let found = row["noise_sigma"].as_f64().unwrap();
        assert!((found / sigma - 1.0).abs() < 0.15, "{name}: sigma {found}");
        assert_eq!(row["noise_white"], true, "{name}");
        if name != "saw" {
            assert_eq!(row["outcome"], "recommended", "{name}");
            let deviation = row["deviation"].as_f64().unwrap();
            assert!(
                (deviation / (2.0 * sigma) - 1.0).abs() < 0.15,
                "{name}: deviation {deviation}"
            );
            assert!(row["rmse"].as_f64().unwrap() <= row["target_rmse"].as_f64().unwrap());
        }
    }
    for name in [
        "temp1",
        "temp2",
        "flow1",
        "flow2",
        "level",
        "saw",
        "quantised",
        "coloured",
    ] {
        let row = tag(&rows, name);
        assert_eq!(row["outcome"], "recommended", "{name}");
        let (read, kept) = (
            row["points_read"].as_f64().unwrap(),
            row["points_kept"].as_f64().unwrap(),
        );
        assert_eq!(read, 14400.0);
        assert!((row["ratio"].as_f64().unwrap() - read / kept).abs() < 1e-9);
        assert!(
            (row["saving_percent"].as_f64().unwrap() - 100.0 * (1.0 - kept / read)).abs() < 1e-9
        );
        assert!(row["max_error"].as_f64().unwrap() >= row["rmse"].as_f64().unwrap());
        assert!(row["max_error"].as_f64().unwrap() <= row["max_error_limit"].as_f64().unwrap());
        assert!(
            (row["exception_deviation"].as_f64().unwrap()
                - row["deviation"].as_f64().unwrap() / 2.0)
                .abs()
                < 1e-12
        );
    }
    for name in ["step", "pump_on"] {
        assert_eq!(tag(&rows, name)["type"], "discrete/step");
        assert_eq!(tag(&rows, name)["outcome"], "report_on_change");
    }
    assert_eq!(tag(&rows, "step")["points_kept"], 3);
    assert_eq!(tag(&rows, "pump_on")["points_kept"], 8);
    let flat = tag(&rows, "constant");
    assert_eq!(
        (&flat["type"], &flat["outcome"]),
        (&Value::from("constant"), &Value::from("constant"))
    );
    assert!((tag(&rows, "quantised")["grid_step"].as_f64().unwrap() - 0.01).abs() < 1e-9);
    let coloured = tag(&rows, "coloured");
    assert_eq!(coloured["noise_white"], false);
    assert!(coloured["flags"]
        .as_array()
        .unwrap()
        .iter()
        .any(|f| f.as_str().unwrap().contains("not white")));
    let noisy = tag(&rows, "noisy");
    assert_eq!(noisy["outcome"], "no_setting");
    assert!(
        noisy["deviation"].is_null() && noisy["ratio"].is_null() && noisy["max_error"].is_null()
    );
    assert!(noisy["reason"]
        .as_str()
        .unwrap()
        .contains("even the finest setting"));
}

#[test]
fn demo_terminal_and_exit_code() {
    let dir = workdir("terminal");
    let out = run(&dir, &["demo", "--no-open"]);
    assert_eq!(out.status.code(), Some(1), "one tag has no setting");
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(text.starts_with("The recommended settings keep"), "{text}");
    assert!(text.contains("no setting meets the target"));
    assert!(dir.join("swingtune-demo.swingtune.html").exists());
}

#[test]
fn json_is_byte_identical_on_two_runs() {
    let dir = workdir("identical");
    let a = run(&dir, &["demo", "--json", "--no-open"]).stdout;
    let b = run(&dir, &["demo", "--json", "--no-open"]).stdout;
    assert!(!a.is_empty() && a == b);
}

#[test]
fn export_writes_one_row_per_tag() {
    let dir = workdir("export");
    let out = run(&dir, &["demo", "--no-open", "--export", "settings.csv"]);
    assert!(out.status.code().is_some_and(|c| c < 2));
    let text = std::fs::read_to_string(dir.join("settings.csv")).unwrap();
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines[0], "tag,type,noise_sigma,compression_deviation,exception_deviation,percent_of_span,expected_ratio,outcome");
    assert_eq!(lines.len(), 13);
    let temp1: Vec<&str> = lines
        .iter()
        .find(|l| l.starts_with("temp1,"))
        .unwrap()
        .split(',')
        .collect();
    assert_eq!(temp1[1], "analog");
    let (dev, exc) = (
        temp1[3].parse::<f64>().unwrap(),
        temp1[4].parse::<f64>().unwrap(),
    );
    assert!((dev / 2.0 - exc).abs() < 1e-12);
    assert!(temp1[6].parse::<f64>().unwrap() > 1.0);
    assert!(
        lines
            .iter()
            .any(|l| l.starts_with("noisy,analog,")
                && l.ends_with(",,,,,no setting meets the target"))
    );
    assert!(lines
        .iter()
        .any(|l| l.starts_with("step,discrete/step,,0,0,0,") && l.ends_with("report on change")));
}

#[test]
fn limits_change_the_outcome() {
    let dir = workdir("limits");
    let strict = demo_json(&dir, &["--max-error-pct", "0.5"]);
    assert_eq!(tag(&strict, "temp2")["outcome"], "no_setting");
    assert!(
        (tag(&strict, "temp1")["max_error_limit"].as_f64().unwrap()
            - 0.005 * tag(&strict, "temp1")["span"].as_f64().unwrap())
        .abs()
            < 1e-9
    );
    let absolute = demo_json(&dir, &["--max-error", "0.4"]);
    assert_eq!(tag(&absolute, "temp1")["max_error_limit"], 0.4);
    assert_eq!(tag(&absolute, "temp1")["outcome"], "recommended");
    assert!(tag(&absolute, "temp1")["max_error"].as_f64().unwrap() <= 0.4);
    let loose = demo_json(&dir, &["--noise-factor", "0.5"]);
    assert!(
        tag(&loose, "temp1")["deviation"].as_f64().unwrap()
            < tag(&demo_json(&dir, &[]), "temp1")["deviation"]
                .as_f64()
                .unwrap()
    );
    let timed = demo_json(&dir, &["--max-interval", "0"]);
    assert_eq!(tag(&timed, "temp1")["outcome"], "recommended");
}

#[test]
fn out_option_and_long_format() {
    let dir = workdir("long");
    let mut text = String::from("time,tag,value\n");
    for i in 0..800 {
        let t = 1_772_431_200 + i;
        let noise = if i % 2 == 0 { 0.05 } else { -0.05 };
        text.push_str(&format!(
            "{t},a,{}\n{t},b,{}\n",
            10.0 + 0.01 * i as f64 + noise,
            5.0 + (i as f64 / 50.0).sin() + noise
        ));
    }
    std::fs::write(dir.join("long.csv"), text).unwrap();
    let out = run(
        &dir,
        &["long.csv", "--no-open", "--out", "result.html", "--json"],
    );
    assert!(
        out.status.code().is_some_and(|c| c < 2),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(dir.join("result.html").exists());
    let data: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(data["tags"].as_array().unwrap().len(), 2);
}

#[test]
fn a_short_tag_is_reported_not_guessed() {
    let dir = workdir("short");
    let mut text = String::from("time,v\n");
    for i in 0..100 {
        text.push_str(&format!("{},{}\n", 1_772_431_200 + i, i % 5));
    }
    std::fs::write(dir.join("short.csv"), text).unwrap();
    let out = run(&dir, &["short.csv", "--json", "--no-open"]);
    assert_eq!(out.status.code(), Some(1));
    let data: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(data["tags"][0]["outcome"], "error");
    assert!(data["tags"][0]["reason"]
        .as_str()
        .unwrap()
        .contains("at least 500"));
}

#[test]
fn bad_input_exits_two_with_a_message() {
    let dir = workdir("bad");
    std::fs::write(dir.join("empty.csv"), "").unwrap();
    std::fs::write(dir.join("header.csv"), "time,a,b\n").unwrap();
    std::fs::write(dir.join("one.csv"), "time,a\n2026-03-02 06:00:00,1\n").unwrap();
    std::fs::write(
        dir.join("words.csv"),
        "time,a\n2026-03-02 06:00:00,x\n2026-03-02 06:00:01,y\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("binary.csv"),
        [0u8, 159, 146, 150, 0, 1, 2, 0, 255, 254],
    )
    .unwrap();
    std::fs::write(
        dir.join("latin.csv"),
        b"time,a\n2026-03-02 06:00:00,1\n\xe9\xe9\xff\n",
    )
    .unwrap();
    for file in [
        "missing.csv",
        "empty.csv",
        "header.csv",
        "words.csv",
        "binary.csv",
    ] {
        let out = run(&dir, &[file, "--no-open"]);
        assert_eq!(out.status.code(), Some(2), "{file}");
        assert!(
            String::from_utf8_lossy(&out.stderr).starts_with("swingtune: "),
            "{file}"
        );
    }
    let one = run(&dir, &["one.csv", "--no-open"]);
    assert!(
        matches!(one.status.code(), Some(1 | 2)),
        "one row is reported, not guessed"
    );
    let latin = run(&dir, &["latin.csv", "--no-open"]);
    assert!(latin.status.code().is_some(), "no crash on odd bytes");
    for args in [
        vec!["demo", "--noise-factor", "NaN"],
        vec!["demo", "--noise-factor", "0"],
        vec!["demo", "--max-error", "-1"],
        vec!["demo", "--max-error-pct", "250"],
        vec!["demo", "--max-interval", "-5"],
        vec!["demo", "--max-error", "1", "--max-error-pct", "1"],
        vec!["demo", "--nonsense"],
    ] {
        let mut args = args;
        args.push("--no-open");
        assert_eq!(run(&dir, &args).status.code(), Some(2), "{args:?}");
    }
}

#[test]
fn version_names_the_authors() {
    let out = run(&workdir("version"), &["--version"]);
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(text.contains("Yunus Emre Vurgun & Fable 5.2") && out.status.success());
}

#[test]
fn select_tags_before_tuning_and_reject_collisions() {
    let dir = workdir("selected");
    let rows = demo_json(
        &dir,
        &["--tag", "flow1", "--tag", "temp1", "--tag", "flow1"],
    );
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0]["tag"], "temp1");
    assert_eq!(rows[1]["tag"], "flow1");
    let file = "swingtune-demo.csv";
    let before = std::fs::read(dir.join(file)).unwrap();
    for args in [
        vec![file, "--tag", "missing"],
        vec![file, "--export", file],
        vec![file, "--out", "x.csv", "--export", "./x.csv"],
    ] {
        assert_eq!(run(&dir, &args).status.code(), Some(2));
    }
    assert_eq!(std::fs::read(dir.join(file)).unwrap(), before);
    assert!(!dir.join("x.csv").exists());
    std::fs::remove_dir_all(dir).unwrap();
}
