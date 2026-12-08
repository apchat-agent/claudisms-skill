//! POS-assisted rules: agency and preframe.

mod common;

use common::{manifest, run_iso, tmp_dir};

fn pos_rules() -> String {
    manifest()
        .join("rules/rules-pos.toml")
        .to_str()
        .unwrap()
        .to_string()
}

#[test]
fn agency_requires_inanimate_subject() {
    let rules = pos_rules();
    let positive = run_iso(
        &[
            "--rules",
            &rules,
            "--no-stats",
            "--min-severity",
            "info",
            "-",
        ],
        Some("the median hides the cliff"),
    );
    assert_eq!(positive.code, 1, "stdout: {}", positive.stdout);
    let lines: Vec<&str> = positive.stdout.lines().collect();
    assert_eq!(lines.len(), 1, "stdout: {}", positive.stdout);
    assert!(
        lines[0].contains("abstraction-agency-pos"),
        "line: {}",
        lines[0]
    );
    assert!(lines[0].contains("agency"), "line: {}", lines[0]);
    assert!(lines[0].contains("median hides"), "line: {}", lines[0]);

    let negative = run_iso(
        &[
            "--rules",
            &rules,
            "--no-stats",
            "--min-severity",
            "info",
            "-",
        ],
        Some("the reviewer hides the cliff"),
    );
    assert_eq!(negative.code, 0, "stdout: {}", negative.stdout);
    assert!(negative.stdout.is_empty(), "stdout: {}", negative.stdout);
}

#[test]
fn preframe_requires_evaluative_work_pair() {
    let rules = pos_rules();
    let positive = run_iso(
        &[
            "--rules",
            &rules,
            "--no-stats",
            "--min-severity",
            "info",
            "-",
        ],
        Some("solid work: 3 controls"),
    );
    assert_eq!(positive.code, 1, "stdout: {}", positive.stdout);
    let lines: Vec<&str> = positive.stdout.lines().collect();
    assert_eq!(lines.len(), 1, "stdout: {}", positive.stdout);
    assert!(lines[0].contains("preframe"), "line: {}", lines[0]);
    assert!(lines[0].contains("info"), "line: {}", lines[0]);

    let negative = run_iso(
        &[
            "--rules",
            &rules,
            "--no-stats",
            "--min-severity",
            "info",
            "-",
        ],
        Some("the work took 3 days"),
    );
    assert_eq!(negative.code, 0, "stdout: {}", negative.stdout);
    assert!(negative.stdout.is_empty(), "stdout: {}", negative.stdout);
}

#[test]
fn preframe_explicit_max_gap_in_test_rules_is_honored() {
    let dir = tmp_dir("preframe-max-gap");
    let rules = dir.join("rules.toml");
    std::fs::write(
        &rules,
        r#"
[[rule]]
id         = 'preframe'
kind       = 'preframe'
severity   = 'info'
hint       = 'test preframe'
work_nouns = ['work']
eval_words = ['solid']
max_gap    = 0
"#,
    )
    .unwrap();

    let gap_zero = run_iso(
        &[
            "--rules",
            rules.to_str().unwrap(),
            "--no-stats",
            "--min-severity",
            "info",
            "-",
        ],
        Some("the work is solid."),
    );
    assert_eq!(gap_zero.code, 0, "gap 0 must reject one intervening word");
    assert!(gap_zero.stdout.is_empty(), "stdout: {}", gap_zero.stdout);

    std::fs::write(&rules, rules_text_with_max_gap(1)).unwrap();
    let gap_one = run_iso(
        &[
            "--rules",
            rules.to_str().unwrap(),
            "--no-stats",
            "--min-severity",
            "info",
            "-",
        ],
        Some("the work is solid."),
    );
    assert_eq!(gap_one.code, 1, "gap 1 must accept one intervening word");
    assert_eq!(
        gap_one.stdout.lines().count(),
        1,
        "stdout: {}",
        gap_one.stdout
    );
}

fn rules_text_with_max_gap(max_gap: usize) -> String {
    format!(
        "[[rule]]\nid = 'preframe'\nkind = 'preframe'\nseverity = 'info'\nhint = 'test preframe'\nwork_nouns = ['work']\neval_words = ['solid']\nmax_gap = {max_gap}\n"
    )
}
