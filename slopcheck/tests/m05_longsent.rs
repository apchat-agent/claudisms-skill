//! Long-sentence and per-check inline-code span weighting acceptance tests.

mod common;

use common::run_quiet;

fn prose_words(count: usize) -> String {
    (1..=count)
        .map(|index| format!("word{index}"))
        .collect::<Vec<_>>()
        .join(" ")
}

#[test]
fn long_sentence_uses_strictly_more_than_max_words() {
    let at_limit = run_quiet(
        &["--min-severity", "info", "-"],
        Some(&format!("{}.", prose_words(35))),
    );
    assert_eq!(at_limit.code, 0, "stdout: {}", at_limit.stdout);
    assert!(at_limit.stdout.is_empty(), "stdout: {}", at_limit.stdout);

    let over_limit = run_quiet(
        &["--min-severity", "info", "-"],
        Some(&format!("{}.", prose_words(36))),
    );
    assert_eq!(over_limit.code, 1, "stdout: {}", over_limit.stdout);
    assert_eq!(
        over_limit.stdout.lines().count(),
        1,
        "stdout: {}",
        over_limit.stdout
    );
    assert!(over_limit.stdout.contains("long-sentence"));
}

#[test]
fn long_sentence_ignores_inline_code_but_staccato_counts_each_span() {
    let mut code_heavy = prose_words(20);
    for index in 1..=30 {
        code_heavy.push_str(&format!(" `code{index}`"));
    }
    code_heavy.push('.');

    let long_sentence = run_quiet(&["--min-severity", "info", "-"], Some(&code_heavy));
    assert_eq!(long_sentence.code, 0, "stdout: {}", long_sentence.stdout);
    assert!(
        long_sentence.stdout.is_empty(),
        "stdout: {}",
        long_sentence.stdout
    );

    let staccato = run_quiet(
        &["-"],
        Some("Review `a` `b` `c` `d`. Review `e` `f` `g` `h`. Review `i` `j` `k` `l`."),
    );
    assert_eq!(staccato.code, 0, "stdout: {}", staccato.stdout);
    assert!(staccato.stdout.is_empty(), "stdout: {}", staccato.stdout);
}
