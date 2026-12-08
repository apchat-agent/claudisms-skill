//! Acceptance tests 14-20: JSON output, exit codes, stdin, truncation,
//! stats failures, running over SPEC.md, discovery order.

mod common;

use common::{fixture, run_iso, run_quiet, spec_file, tmp_dir};

/// Acceptance test 14: --format json parses and its findings match the text
/// output finding-for-finding.
#[test]
fn t14_json_matches_text() {
    let text = run_quiet(&[fixture("json.md")], None);
    let js = run_quiet(&["--format", "json", fixture("json.md")], None);
    assert_eq!(text.code, 1);
    assert_eq!(js.code, 1);

    let v: serde_json::Value = serde_json::from_str(&js.stdout).expect("json parses");
    assert_eq!(v["version"], 1);
    assert_eq!(v["exit"], 1);
    let jf = v["files"][0]["findings"]
        .as_array()
        .expect("findings array");

    let text_lines: Vec<&str> = text.stdout.lines().collect();
    assert_eq!(
        jf.len(),
        text_lines.len(),
        "json: {}\ntext: {}",
        js.stdout,
        text.stdout
    );
    for (f, l) in jf.iter().zip(text_lines.iter()) {
        // Text line: FILE:LINE:COL  RULE  SEVERITY  "text"  -> hint
        let head: Vec<&str> = l.split("  ").collect();
        assert!(head.len() >= 3, "line: {l}");
        let loc: Vec<&str> = head[0].rsplitn(3, ':').collect();
        let line: usize = loc[1].parse().unwrap();
        let col: usize = loc[0].parse().unwrap();
        assert_eq!(f["rule"].as_str().unwrap(), head[1]);
        assert_eq!(f["severity"].as_str().unwrap(), head[2]);
        assert_eq!(f["line"].as_u64().unwrap() as usize, line);
        assert_eq!(f["col"].as_u64().unwrap() as usize, col);
        assert!(f["kind"].is_string());
        assert!(f["hint"].is_string());
        assert!(f["text"].is_string());
        assert!(f["sentence"].is_string());
    }
}

/// Acceptance test 15: exit 2 for a rules file with a duplicate id, an
/// unknown field, or an uncompilable regex.
#[test]
fn t15_bad_rules_files_exit_two() {
    for f in ["bad-dup.toml", "bad-unknown.toml", "bad-regex.toml"] {
        let r = run_iso(
            &["--rules", &fixture(f), "--no-stats", "-"],
            Some("hello there friend"),
        );
        assert_eq!(
            r.code, 2,
            "fixture {f}: stdout={} stderr={}",
            r.stdout, r.stderr
        );
        assert!(r.stdout.is_empty(), "fixture {f}: {}", r.stdout);
        assert!(!r.stderr.is_empty(), "fixture {f} must explain the failure");
    }
}

/// Acceptance test 16: stdin mode reports `<stdin>` and exits 1.
#[test]
fn t16_stdin_mode() {
    let r = run_iso(
        &["--rules", &common::rules_file(), "--no-stats", "-"],
        Some("It is not X. It is Y."),
    );
    assert_eq!(r.code, 1, "stdout: {} stderr: {}", r.stdout, r.stderr);
    assert!(r.stdout.contains("<stdin>"), "stdout: {}", r.stdout);
}

/// Acceptance test 17: --max-findings 2 on five findings prints two plus the
/// suppressed line, and still exits 1.
#[test]
fn t17_max_findings() {
    let r = run_quiet(&[fixture("five.md")], None);
    assert_eq!(r.code, 1);
    assert_eq!(r.stdout.lines().count(), 5, "stdout: {}", r.stdout);

    let r = run_quiet(&["--max-findings", "2", fixture("five.md")], None);
    assert_eq!(r.code, 1, "truncation must not change the exit code");
    let lines: Vec<&str> = r.stdout.lines().collect();
    assert_eq!(lines.len(), 3, "stdout: {}", r.stdout);
    assert_eq!(
        lines[2], "... 3 more findings suppressed",
        "stdout: {}",
        r.stdout
    );
}

/// Acceptance test 18: a non-creatable stats path leaves exit code and stdout
/// unchanged and prints one stderr line about the stats log.
#[test]
fn t18_stats_failure_is_not_fatal() {
    let tmp = tmp_dir("t18");
    // A regular FILE where the stats DIRECTORY would need to be created.
    let blocker = tmp.join("blocker");
    std::fs::write(&blocker, b"not a directory").unwrap();
    let stats = blocker.join("nested/slop.jsonl");

    let control = run_iso(
        &[
            "--rules",
            &common::rules_file(),
            "--no-stats",
            fixture("statsfail.md"),
        ],
        None,
    );
    let broken = run_iso(
        &[
            "--rules",
            &common::rules_file(),
            "--stats-file",
            stats.to_str().unwrap(),
            fixture("statsfail.md"),
        ],
        None,
    );

    assert_eq!(control.code, 1);
    assert_eq!(
        broken.code, control.code,
        "stats failure must not change exit"
    );
    assert_eq!(broken.stdout, control.stdout);
    let stats_lines = broken
        .stderr
        .lines()
        .filter(|l| l.starts_with("slopcheck:") && l.contains("stats"))
        .count();
    assert_eq!(stats_lines, 1, "exactly one stderr line: {}", broken.stderr);
}

/// Acceptance test 19: running over SPEC.md itself completes without
/// panicking (findings expected — the rule table quotes the tics).
#[test]
fn t19_run_over_spec_no_panic() {
    let r = run_quiet(&[spec_file()], None);
    assert!(
        r.code == 0 || r.code == 1,
        "exit {}: stderr: {}",
        r.code,
        r.stderr
    );
    assert!(!r.stderr.contains("panic"), "stderr: {}", r.stderr);

    let js = run_quiet(&["--format", "json", spec_file()], None);
    assert!(js.code == 0 || js.code == 1);
    let v: serde_json::Value = serde_json::from_str(&js.stdout).expect("json parses");
    assert_eq!(v["version"], 1);
}

/// Acceptance test 20: --rules reproduces the same findings as the default
/// discovery path pointed at the same file — discovery order is honoured.
#[test]
fn t20_discovery_order() {
    let tmp = tmp_dir("t20");
    let rules = common::rules_file();

    let via_flag = run_iso(
        &["--rules", &rules, "--no-stats", fixture("rather.md")],
        None,
    );

    // Discovery step 2: the `rules` key of an explicit --config file.
    let cfg = tmp.join("config.toml");
    std::fs::write(&cfg, format!("rules = '{rules}'\n")).unwrap();
    let via_config = run_iso(
        &[
            "--config",
            cfg.to_str().unwrap(),
            "--no-stats",
            fixture("rather.md"),
        ],
        None,
    );

    // Discovery step 2 via the default config location ($XDG_CONFIG_HOME).
    let xdg = tmp.join("xdg");
    std::fs::create_dir_all(xdg.join("slopcheck")).unwrap();
    std::fs::write(
        xdg.join("slopcheck/config.toml"),
        format!("rules = '{rules}'\n"),
    )
    .unwrap();
    let iso_env_cmd = {
        // run_iso forces XDG_CONFIG_HOME to a fresh dir, so do this one by hand.
        use std::process::Command;
        let home = tmp.join("home");
        std::fs::create_dir_all(&home).unwrap();
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_slopcheck"));
        cmd.args(["--no-stats", fixture("rather.md")])
            .env("XDG_CONFIG_HOME", &xdg)
            .env("HOME", &home)
            .current_dir(&tmp);
        let out = cmd.output().unwrap();
        (
            out.status.code().unwrap_or(-1),
            String::from_utf8_lossy(&out.stdout).to_string(),
        )
    };

    assert_eq!(via_flag.code, 1);
    assert_eq!(
        via_config.stdout, via_flag.stdout,
        "config rules key must match --rules"
    );
    assert_eq!(via_config.code, via_flag.code);
    assert_eq!(
        iso_env_cmd.1, via_flag.stdout,
        "XDG config discovery must match --rules"
    );
    assert_eq!(iso_env_cmd.0, via_flag.code);
}
