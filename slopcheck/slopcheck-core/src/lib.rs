//! In-memory text checking engine shared by the native CLI and the WASM webapp.
//!
//! This crate deliberately has no filesystem, process, clock, CLI, or
//! platform-directory dependencies. Callers provide the document and the TOML
//! rules snapshot, and receive serializable findings and summary counts.

pub mod check;
pub mod rules;
pub mod tagger;
pub mod text;

use std::collections::BTreeMap;

use serde_derive::Serialize;

pub use check::Finding;
pub use rules::{Kind, Rule, Rules, Severity};

/// The result of checking one in-memory text document.
#[derive(Debug, Serialize)]
pub struct CheckResult {
    pub findings: Vec<Finding>,
    pub summary: Summary,
}

/// Counts for the complete, unfiltered finding set.
#[derive(Debug, Serialize)]
pub struct Summary {
    pub total: usize,
    pub per_rule: BTreeMap<String, usize>,
    pub per_severity: BTreeMap<String, usize>,
}

/// Parse `rules_toml`, check `text`, and return every finding.
pub fn check_text(text: &str, rules_toml: &str) -> Result<CheckResult, String> {
    let rules = Rules::from_toml(rules_toml)?;
    Ok(check_text_with_rules(text, &rules, false))
}

/// Check one text with a parsed ruleset. This is the native/wasm shared path.
pub fn check_text_with_rules(text: &str, rules: &Rules, include_quotes: bool) -> CheckResult {
    let doc = text::Doc::build(text, include_quotes);
    let findings = check::run(rules.as_slice(), &doc);
    let mut per_rule = BTreeMap::new();
    let mut per_severity = BTreeMap::new();
    for finding in &findings {
        *per_rule.entry(finding.rule.clone()).or_insert(0) += 1;
        *per_severity
            .entry(finding.severity.as_str().to_string())
            .or_insert(0) += 1;
    }
    CheckResult {
        summary: Summary {
            total: findings.len(),
            per_rule,
            per_severity,
        },
        findings,
    }
}

#[cfg(test)]
mod tests {
    use super::check_text;

    // This is the same fixture used by the CLI acceptance suite. The distant
    // preframe pair is intentionally removed by the tightened default gap.
    #[test]
    fn fixture_count_matches_cli_contract() {
        let text = include_str!("../../tests/fixtures/rather.md");
        let rules = include_str!("../../rules/rules.toml");
        let result = check_text(text, rules).expect("canonical rules compile");
        assert_eq!(result.findings.len(), 1);
        assert_eq!(result.summary.per_rule["contrast-pair-rather"], 1);
        assert_eq!(
            result
                .summary
                .per_rule
                .get("preframe")
                .copied()
                .unwrap_or(0),
            0
        );
    }
}
