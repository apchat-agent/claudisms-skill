//! Acceptance tests 1-9: clean runs, markdown awareness, positions.

mod common;

use common::{fixture, run_quiet};

/// Acceptance test 1: the refreshed snapshot's POS agency rule reports the
/// dashboard phrasing at the warn threshold.
#[test]
fn t01_current_rules_reports_dashboard_agency() {
    let r = run_quiet(&[fixture("clean.md")], None);
    // Current rules added abstraction-agency-pos to the canonical snapshot;
    // this pre-refresh clean fixture now intentionally has one finding.
    assert_eq!(r.code, 1, "stdout: {}\nstderr: {}", r.stdout, r.stderr);
    assert_eq!(r.stdout.lines().count(), 1, "stdout: {}", r.stdout);
    assert!(
        r.stdout.contains("abstraction-agency-pos"),
        "stdout: {}",
        r.stdout
    );
}

/// Acceptance test 2: one `rather than` exits 1, prints exactly one line
/// naming contrast-pair-rather with correct 1-based line and column.
#[test]
fn t02_single_finding_line_and_col() {
    let r = run_quiet(&[fixture("rather.md")], None);
    assert_eq!(r.code, 1);
    let lines: Vec<&str> = r.stdout.lines().collect();
    assert_eq!(lines.len(), 1, "stdout: {}", r.stdout);
    assert!(
        lines[0].contains("contrast-pair-rather"),
        "line: {}",
        lines[0]
    );
    assert!(
        lines[0].starts_with(&format!("{}:1:24", fixture("rather.md"))),
        "line: {}",
        lines[0]
    );
}

/// Acceptance test 3: the phrase inside a fenced code block produces no
/// finding.
#[test]
fn t03_fenced_code_skipped() {
    let r = run_quiet(&[fixture("fenced.md")], None);
    assert_eq!(r.code, 0, "stdout: {}", r.stdout);
    assert!(r.stdout.is_empty());
}

/// Acceptance test 4: the phrase inside inline backticks produces no finding.
#[test]
fn t04_inline_code_skipped() {
    let r = run_quiet(&[fixture("inline.md")], None);
    assert_eq!(r.code, 0, "stdout: {}", r.stdout);
    assert!(r.stdout.is_empty());
}

/// Acceptance test 5: the phrase inside YAML front matter produces no finding.
#[test]
fn t05_front_matter_skipped() {
    let r = run_quiet(&[fixture("frontmatter.md")], None);
    assert_eq!(r.code, 0, "stdout: {}", r.stdout);
    assert!(r.stdout.is_empty());
}

/// Acceptance test 6: the phrase inside a block quote produces no finding by
/// default, one with --include-quotes.
#[test]
fn t06_block_quotes() {
    let r = run_quiet(&[fixture("quote.md")], None);
    assert_eq!(r.code, 0, "stdout: {}", r.stdout);
    assert!(r.stdout.is_empty());

    let r = run_quiet(&["--include-quotes", fixture("quote.md")], None);
    assert_eq!(r.code, 1, "stdout: {}", r.stdout);
    let lines: Vec<&str> = r.stdout.lines().collect();
    assert_eq!(lines.len(), 1, "stdout: {}", r.stdout);
    assert!(
        lines[0].contains("contrast-pair-rather"),
        "line: {}",
        lines[0]
    );
    assert!(
        lines[0].contains(":3:"),
        "quoted line is line 3: {}",
        lines[0]
    );
}

/// Acceptance test 7: URL is never linted; link TEXT is.
#[test]
fn t07_link_text_not_url() {
    let r = run_quiet(&[fixture("link.md")], None);
    assert_eq!(r.code, 1);
    let lines: Vec<&str> = r.stdout.lines().collect();
    // Current rules add abstraction-agency-pos to this fixture's first
    // sentence; the link-text assertion still requires the rather-than
    // finding on line 2 and confirms the URL itself is not linted.
    assert_eq!(lines.len(), 2, "stdout: {}", r.stdout);
    assert!(
        lines[0].contains("abstraction-agency-pos") && lines[0].contains(":1:5"),
        "line: {}",
        lines[0]
    );
    assert!(
        lines[1].starts_with(&format!("{}:2:24", fixture("link.md"))),
        "finding must be on line 2 (the link text), got: {}",
        lines[1]
    );
}

/// Acceptance test 8: hard-wrapped sentence fires exactly once and reports
/// the line of the match start.
#[test]
fn t08_hard_wrapped_sentence() {
    let r = run_quiet(&[fixture("wrapped.md")], None);
    assert_eq!(r.code, 1);
    let lines: Vec<&str> = r.stdout.lines().collect();
    assert_eq!(lines.len(), 1, "stdout: {}", r.stdout);
    assert!(
        lines[0].starts_with(&format!("{}:1:26", fixture("wrapped.md"))),
        "match starts on line 1 at the char position of `rather`: {}",
        lines[0]
    );
}

/// Acceptance test 9: line/col are against the ORIGINAL file even when a
/// fenced block precedes the finding.
#[test]
fn t09_positions_after_fence() {
    let r = run_quiet(&[fixture("fenced-offset.md")], None);
    assert_eq!(r.code, 1);
    let lines: Vec<&str> = r.stdout.lines().collect();
    assert_eq!(lines.len(), 1, "stdout: {}", r.stdout);
    assert!(
        lines[0].starts_with(&format!("{}:5:24", fixture("fenced-offset.md"))),
        "finding must report original line 5 col 24, got: {}",
        lines[0]
    );
}
