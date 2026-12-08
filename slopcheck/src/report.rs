//! Text and JSON output.

use std::io::Write;

use serde_derive::Serialize;

use slopcheck_core::{Finding, Severity};

#[derive(Clone, Copy, Debug, PartialEq, Eq, clap::ValueEnum)]
pub enum Format {
    Text,
    Json,
}

pub struct FileReport {
    pub name: String,
    /// Findings at or above --min-severity, in report order.
    pub findings: Vec<Finding>,
    /// Findings below --min-severity (logged to stats, not printed).
    pub below_threshold: usize,
}

#[derive(Serialize)]
struct JsonFinding<'a> {
    rule: &'a str,
    severity: &'a str,
    line: usize,
    col: usize,
    text: &'a str,
    sentence: &'a str,
    hint: &'a str,
    kind: &'a str,
}

#[derive(Serialize)]
struct JsonFile<'a> {
    file: &'a str,
    findings: Vec<JsonFinding<'a>>,
    suppressed: usize,
}

#[derive(Serialize)]
struct JsonOut<'a> {
    version: u32,
    files: Vec<JsonFile<'a>>,
    exit: u8,
}

fn severity_breakdown(findings: &[Finding]) -> String {
    let mut parts = Vec::new();
    for sev in [Severity::Error, Severity::Warn, Severity::Info] {
        let n = findings.iter().filter(|f| f.severity == sev).count();
        if n > 0 {
            parts.push(format!("{} {}", n, sev.as_str()));
        }
    }
    parts.join(", ")
}

pub fn print_text(
    out: &mut impl Write,
    err: &mut impl Write,
    reports: &[FileReport],
    max_findings: Option<usize>,
) {
    for report in reports {
        let total = report.findings.len();
        let shown = max_findings.map(|n| total.min(n)).unwrap_or(total);
        for f in &report.findings[..shown] {
            let _ = writeln!(
                out,
                "{}:{}:{}  {}  {}  \"{}\"  -> {}",
                report.name,
                f.line,
                f.col,
                f.rule,
                f.severity.as_str(),
                f.excerpt,
                f.hint
            );
        }
        if shown < total {
            let _ = writeln!(out, "... {} more findings suppressed", total - shown);
        }
        // Summary to stderr so stdout stays greppable.
        let breakdown = severity_breakdown(&report.findings);
        let mut summary = format!("{}: {} findings", report.name, total);
        if !breakdown.is_empty() {
            summary.push_str(&format!(" ({breakdown})"));
        }
        if report.below_threshold > 0 {
            summary.push_str(&format!(
                ", {} suppressed below threshold",
                report.below_threshold
            ));
        }
        let _ = writeln!(err, "{summary}");
    }
}

pub fn print_json(out: &mut impl Write, err: &mut impl Write, reports: &[FileReport], exit: u8) {
    let files = reports
        .iter()
        .map(|r| JsonFile {
            file: &r.name,
            findings: r
                .findings
                .iter()
                .map(|f| JsonFinding {
                    rule: &f.rule,
                    severity: f.severity.as_str(),
                    line: f.line,
                    col: f.col,
                    text: &f.text,
                    sentence: &f.sentence,
                    hint: &f.hint,
                    kind: f.kind,
                })
                .collect(),
            suppressed: r.below_threshold,
        })
        .collect();
    let out_obj = JsonOut {
        version: 1,
        files,
        exit,
    };
    let _ = writeln!(
        out,
        "{}",
        serde_json::to_string_pretty(&out_obj).unwrap_or_else(|_| "{}".to_string())
    );
    // The stderr summary is still printed in JSON mode.
    for report in reports {
        let breakdown = severity_breakdown(&report.findings);
        let mut summary = format!("{}: {} findings", report.name, report.findings.len());
        if !breakdown.is_empty() {
            summary.push_str(&format!(" ({breakdown})"));
        }
        if report.below_threshold > 0 {
            summary.push_str(&format!(
                ", {} suppressed below threshold",
                report.below_threshold
            ));
        }
        let _ = writeln!(err, "{summary}");
    }
}
