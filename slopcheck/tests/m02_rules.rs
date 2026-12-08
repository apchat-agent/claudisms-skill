//! Acceptance tests 10-13: pair, density, sentence rules, stats log.

mod common;

use common::{fixture, run_iso, tmp_dir};

/// Acceptance test 10: negation-first-reveal fires on two consecutive
/// sentences in one paragraph, not across paragraphs.
#[test]
fn t10_pair_same_paragraph_only() {
    let r = run_iso(
        &[
            "--rules",
            &common::rules_file(),
            "--no-stats",
            fixture("negation-same.md"),
        ],
        None,
    );
    assert_eq!(r.code, 1, "stdout: {}", r.stdout);
    let lines: Vec<&str> = r.stdout.lines().collect();
    assert_eq!(lines.len(), 1, "stdout: {}", r.stdout);
    assert!(
        lines[0].contains("negation-first-reveal"),
        "line: {}",
        lines[0]
    );
    assert!(lines[0].contains("error"), "line: {}", lines[0]);
    // The finding is reported at the SECOND sentence (the reveal).
    assert!(
        lines[0].contains("negation-same.md:1:23"),
        "reveal starts at col 23: {}",
        lines[0]
    );

    let r = run_iso(
        &[
            "--rules",
            &common::rules_file(),
            "--no-stats",
            fixture("negation-split.md"),
        ],
        None,
    );
    assert_eq!(r.code, 0, "stdout: {}", r.stdout);
    assert!(r.stdout.is_empty());
}

/// Acceptance test 11: em-dash-density fires once for three em dashes in a
/// paragraph, not at all for two.
#[test]
fn t11_em_dash_density() {
    // Current rules demoted em-dash-density to info; request info explicitly
    // so this regression still verifies the three-dash threshold.
    let r = run_iso(
        &[
            "--rules",
            &common::rules_file(),
            "--no-stats",
            "--min-severity",
            "info",
            fixture("emdash3.md"),
        ],
        None,
    );
    assert_eq!(r.code, 1);
    let lines: Vec<&str> = r.stdout.lines().collect();
    assert_eq!(lines.len(), 1, "stdout: {}", r.stdout);
    assert!(lines[0].contains("em-dash-density"), "line: {}", lines[0]);
    assert!(lines[0].contains("[paragraph]"), "line: {}", lines[0]);

    let r = run_iso(
        &[
            "--rules",
            &common::rules_file(),
            "--no-stats",
            fixture("emdash2.md"),
        ],
        None,
    );
    assert_eq!(r.code, 0, "stdout: {}", r.stdout);
    assert!(r.stdout.is_empty());
}

/// Acceptance test 12: staccato-fragments fires on three consecutive
/// four-word sentences, not on two.
#[test]
fn t12_staccato_fragments() {
    let r = run_iso(
        &[
            "--rules",
            &common::rules_file(),
            "--no-stats",
            fixture("staccato3.md"),
        ],
        None,
    );
    assert_eq!(r.code, 1);
    let lines: Vec<&str> = r.stdout.lines().collect();
    assert_eq!(lines.len(), 1, "stdout: {}", r.stdout);
    assert!(
        lines[0].contains("staccato-fragments"),
        "line: {}",
        lines[0]
    );
    assert!(lines[0].contains("staccato3.md:1:1"), "line: {}", lines[0]);

    let r = run_iso(
        &[
            "--rules",
            &common::rules_file(),
            "--no-stats",
            fixture("staccato2.md"),
        ],
        None,
    );
    assert_eq!(r.code, 0, "stdout: {}", r.stdout);
    assert!(r.stdout.is_empty());
}

/// Acceptance test 13: triad is info — absent at the default threshold,
/// present with --min-severity info, and in the stats log in BOTH cases.
#[test]
fn t13_triad_info_and_stats() {
    let stats = tmp_dir("t13").join("stats.jsonl");

    let r = run_iso(
        &[
            "--rules",
            &common::rules_file(),
            "--stats-file",
            stats.to_str().unwrap(),
            fixture("triad.md"),
        ],
        None,
    );
    assert_eq!(
        r.code, 0,
        "info below warn must not affect exit: {}",
        r.stdout
    );
    assert!(!r.stdout.contains("triad"), "stdout: {}", r.stdout);

    let r2 = run_iso(
        &[
            "--rules",
            &common::rules_file(),
            "--min-severity",
            "info",
            "--stats-file",
            stats.to_str().unwrap(),
            fixture("triad.md"),
        ],
        None,
    );
    assert_eq!(r2.code, 1);
    assert!(r2.stdout.contains("triad"), "stdout: {}", r2.stdout);

    let logged = std::fs::read_to_string(&stats).unwrap();
    let triad_lines = logged
        .lines()
        .filter(|l| l.contains("\"rule\":\"triad\""))
        .count();
    assert_eq!(
        triad_lines, 2,
        "one stats line per run, both runs: {logged}"
    );
}

/// exclude= drops a finding whose sentence matches, on any kind; here the
/// pair rule and the Independent-stream boilerplate that motivated it.
#[test]
fn t_exclude_suppresses_matching_sentence() {
    let dir = tmp_dir("exclude");
    let rules = dir.join("rules.toml");
    std::fs::write(
        &rules,
        r#"
[[rule]]
id       = 'negation-first-reveal'
kind     = 'pair'
severity = 'error'
hint     = 'negation-first setup, then the reveal; cut the setup'
exclude  = 'published for informational purposes'
pattern  = '^(It|This|That|The \w+) (is|was) not\b'
pattern2 = '^(It|This|That) (is|was)\b'
window   = 1
"#,
    )
    .unwrap();
    let boiler = dir.join("boiler.txt");
    std::fs::write(
        &boiler,
        "It is not a product of the IETF. It is published for informational purposes.\n",
    )
    .unwrap();
    let tic = dir.join("tic.txt");
    std::fs::write(&tic, "It is not a plan. It is a wish.\n").unwrap();

    let r = run_iso(
        &[
            "--rules",
            rules.to_str().unwrap(),
            "--no-stats",
            boiler.to_str().unwrap(),
        ],
        None,
    );
    assert_eq!(r.code, 0, "boilerplate must be excluded: {}", r.stdout);

    let r = run_iso(
        &[
            "--rules",
            rules.to_str().unwrap(),
            "--no-stats",
            tic.to_str().unwrap(),
        ],
        None,
    );
    assert_eq!(r.code, 1, "real tic must still fire: {}", r.stdout);
    assert!(r.stdout.contains("negation-first-reveal"), "{}", r.stdout);
}
