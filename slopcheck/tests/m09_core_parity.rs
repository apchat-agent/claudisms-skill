//! Core/CLI parity acceptance coverage.

use std::process::Command;

use serde_json::Value;

#[test]
fn core_and_cli_report_the_same_fixture_count() {
    let manifest = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let fixture = manifest.join("tests/fixtures/rather.md");
    let rules = manifest.join("rules/rules.toml");
    let text = std::fs::read_to_string(&fixture).unwrap();
    let rules_text = std::fs::read_to_string(&rules).unwrap();
    let core = slopcheck_core::check_text(&text, &rules_text).unwrap();

    let output = Command::new(env!("CARGO_BIN_EXE_slopcheck"))
        .args([
            "--rules",
            rules.to_str().unwrap(),
            "--no-stats",
            "--min-severity",
            "info",
            "--format",
            "json",
            fixture.to_str().unwrap(),
        ])
        .env("HOME", std::env::temp_dir())
        .env("XDG_CONFIG_HOME", std::env::temp_dir())
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1));
    let cli: Value = serde_json::from_slice(&output.stdout).unwrap();
    let cli_count = cli["files"][0]["findings"].as_array().unwrap().len();
    assert_eq!(core.findings.len(), cli_count);
    assert_eq!(core.summary.total, cli_count);
}
