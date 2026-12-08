//! Regression coverage for the EWT POS tagger's agency-rule edge cases.

mod common;

use common::{manifest, run_iso};

fn run_pos(sentence: &str) -> common::Run {
    let rules = manifest()
        .join("rules/rules-pos.toml")
        .to_str()
        .unwrap()
        .to_string();
    run_iso(
        &[
            "--rules",
            &rules,
            "--no-stats",
            "--min-severity",
            "info",
            "-",
        ],
        Some(sentence),
    )
}

fn assert_clean(sentence: &str) {
    let result = run_pos(sentence);
    assert_eq!(result.code, 0, "{sentence:?}\nstdout: {}", result.stdout);
    assert!(
        result.stdout.is_empty(),
        "{sentence:?}\nstdout: {}",
        result.stdout
    );
}

fn assert_agency(sentence: &str) {
    let result = run_pos(sentence);
    assert_eq!(result.code, 1, "{sentence:?}\nstdout: {}", result.stdout);
    assert!(
        result.stdout.contains("abstraction-agency-pos"),
        "{sentence:?}\nstdout: {}",
        result.stdout
    );
}

#[test]
fn reduced_relatives_are_not_agency() {
    assert_clean("One control sentence read carefully shows the shape.");
    assert_clean("The false positives ayourtch wanted demoted stay open.");
}

#[test]
fn person_indefinites_are_not_inanimate_subjects() {
    for sentence in [
        "Whoever notices the drift wins.",
        "Anyone who reads the log sees it.",
        "Nobody noticed the missing line.",
    ] {
        assert_clean(sentence);
    }
}

#[test]
fn agency_true_positive_and_existing_fixture_still_fire() {
    assert_agency("The sentence knows where it wants to go.");
    assert_agency("the median hides the cliff");
    let preframe = run_pos("solid work: 3 controls");
    assert_eq!(preframe.code, 1, "stdout: {}", preframe.stdout);
    assert!(
        preframe.stdout.contains("preframe"),
        "stdout: {}",
        preframe.stdout
    );
}

#[test]
fn median_catch_is_recorded_without_being_required() {
    assert_clean("The median sits at 4.2.");
}

#[test]
fn title_case_headings_do_not_fire_agency() {
    // plain-text RFC heading/ToC rows: capitalized plural tags as a verb
    assert_clean("Copyright Notice");
    assert_clean("Types of Redacted Claims");
    assert_clean("Level of Nesting of Claims");
    // prose with one leading capital stays eligible
    assert_agency("The sentence knows where it wants to go.");
}
