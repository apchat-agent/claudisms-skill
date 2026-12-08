//! Enclosing-sentence excerpts and JSON context.

mod common;

use common::{fixture, run_quiet};

fn quoted_excerpt(stdout: &str) -> &str {
    let line = stdout.lines().next().expect("one finding line");
    let start = line.find("  \"").expect("quoted excerpt") + 3;
    let end = line.rfind("\"  ->").expect("excerpt terminator");
    &line[start..end]
}

fn long_mid_sentence() -> String {
    let before = (1..=18)
        .map(|index| format!("before{index}"))
        .collect::<Vec<_>>()
        .join(" ");
    let after = (1..=25)
        .map(|index| format!("after{index}"))
        .collect::<Vec<_>>()
        .join(" ");
    format!("{before} rather than {after}.")
}

#[test]
fn mid_sentence_span_is_marked_inside_full_sentence() {
    let r = run_quiet(
        &["-"],
        Some("This approach is worse rather than better in every way."),
    );
    assert_eq!(r.code, 1, "stdout: {}", r.stdout);
    assert_eq!(
        quoted_excerpt(&r.stdout),
        "This approach is worse >>rather than<< better in every way."
    );
}

#[test]
fn long_sentence_excerpt_is_capped_and_centered_on_span() {
    let input = long_mid_sentence();
    let text = run_quiet(&["-"], Some(&input));
    assert_eq!(text.code, 1, "stdout: {}", text.stdout);
    let excerpt = quoted_excerpt(&text.stdout);
    assert!(excerpt.starts_with('…'), "excerpt: {excerpt}");
    assert!(excerpt.ends_with('…'), "excerpt: {excerpt}");
    assert!(excerpt.contains(">>rather than<<"), "excerpt: {excerpt}");
    assert!(excerpt.chars().count() <= 160, "excerpt: {excerpt}");

    let json = run_quiet(&["--format", "json", "-"], Some(&input));
    let value: serde_json::Value = serde_json::from_str(&json.stdout).unwrap();
    let finding = &value["files"][0]["findings"][0];
    let sentence = finding["sentence"].as_str().unwrap();
    assert!(sentence.starts_with('…'), "sentence: {sentence}");
    assert!(sentence.ends_with('…'), "sentence: {sentence}");
    assert!(sentence.contains("rather than"), "sentence: {sentence}");
    assert!(!sentence.contains(">>"), "sentence: {sentence}");
    assert!(!sentence.contains("<<"), "sentence: {sentence}");
    assert!(sentence.chars().count() <= 160, "sentence: {sentence}");
    assert_eq!(finding["text"], "rather than");
}

#[test]
fn sentence_level_finding_keeps_existing_unmarked_excerpt() {
    let r = run_quiet(&[fixture("staccato3.md")], None);
    assert_eq!(r.code, 1, "stdout: {}", r.stdout);
    assert_eq!(quoted_excerpt(&r.stdout), "Run the first test.");
    assert!(!r.stdout.contains(">>"), "stdout: {}", r.stdout);
    assert!(!r.stdout.contains("<<"), "stdout: {}", r.stdout);
}
