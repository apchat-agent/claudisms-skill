//! Live corpus regression for the binary-side staccato non-prose guard.

mod common;

use std::path::{Path, PathBuf};

use common::{run_iso, tmp_dir};

fn live_rules_path() -> PathBuf {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("rules/rules.toml");
    assert!(path.is_file(), "bundled rules/rules.toml is required");
    path
}

fn without_staccato_exclude(source: &str) -> String {
    let mut in_staccato = false;
    let mut result = String::new();
    for line in source.lines() {
        if line.trim() == "[[rule]]" {
            in_staccato = false;
        }
        if line.contains("id       = 'staccato-fragments'") {
            in_staccato = true;
        }
        if in_staccato && line.trim_start().starts_with("exclude") {
            continue;
        }
        result.push_str(line);
        result.push('\n');
    }
    result
}

#[test]
#[ignore = "requires the live id-corpus and wiki rules outside this repository"]
fn tyndale_timeline_and_symbol_runs_have_sane_positions() {
    // Needs draft-davis-tyndale-00.txt (an IETF Internet-Draft, not shipped
    // here); point SLOPCHECK_TYNDALE at a copy to run this regression.
    let Some(corpus) = std::env::var_os("SLOPCHECK_TYNDALE").map(PathBuf::from) else {
        eprintln!("SKIP: set SLOPCHECK_TYNDALE to draft-davis-tyndale-00.txt");
        return;
    };
    let live_rules = live_rules_path();
    let source = std::fs::read_to_string(&live_rules).expect("read live wiki rules");
    let rules_without_exclude = without_staccato_exclude(&source);
    let scratch = tmp_dir("staccato-live").join("rules.toml");
    std::fs::write(&scratch, rules_without_exclude).expect("write scratch rules");

    let corpus_arg = corpus.to_str().expect("corpus path is UTF-8");
    let rules_arg = scratch.to_str().expect("rules path is UTF-8");
    let result = run_iso(
        &[
            "--rules",
            rules_arg,
            "--no-stats",
            "--min-severity",
            "warn",
            corpus_arg,
        ],
        None,
    );
    assert_eq!(
        result.code, 1,
        "stdout: {}\nstderr: {}",
        result.stdout, result.stderr
    );

    let staccato: Vec<&str> = result
        .stdout
        .lines()
        .filter(|line| line.contains("  staccato-fragments  "))
        .collect();
    assert!(staccato.len() >= 6, "stdout: {}", result.stdout);

    let expected_lines = [433, 471, 479, 486, 503, 1878];
    let corpus_text = std::fs::read_to_string(&corpus).expect("read tyndale corpus");
    let prefix = format!("{corpus_arg}:");
    for expected_line in expected_lines {
        let finding = staccato
            .iter()
            .find(|finding| finding.contains(&format!(":{expected_line}:")))
            .unwrap_or_else(|| {
                panic!(
                    "no staccato finding on line {expected_line}: {}",
                    result.stdout
                )
            });
        let location = finding
            .strip_prefix(&prefix)
            .and_then(|line| line.split_whitespace().next())
            .expect("finding starts with corpus line and column");
        let (line, col) = location.split_once(':').expect("line:col");
        let line: usize = line.parse().expect("numeric line");
        let col: usize = col.parse().expect("numeric column");
        assert_eq!(line, expected_line, "finding: {finding}");
        let source_line = corpus_text
            .lines()
            .nth(line - 1)
            .expect("finding line exists in corpus");
        assert!(
            (1..=source_line.chars().count()).contains(&col),
            "column {col} is outside line {line}: {finding}"
        );
    }
}
