//! CLI, exit codes, wiring.

mod config;
mod report;
mod stats;

use std::io::{Read, Write};
use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Parser, ValueEnum};

use report::{FileReport, Format};
use slopcheck_core::Severity;

/// Flag Claude-isms in text mechanically, before a human reads it.
/// It flags; it never rewrites, and it never calls an LLM.
#[derive(Parser)]
#[command(name = "slopcheck", version, about)]
pub struct Cli {
    /// Rules file to load (overrides config file and built-in default path).
    #[arg(long, value_name = "FILE")]
    pub rules: Option<PathBuf>,

    /// Config file to load (overrides $XDG_CONFIG_HOME/slopcheck/config.toml).
    #[arg(long, value_name = "FILE")]
    pub config: Option<PathBuf>,

    /// Only findings at or above this severity are printed and counted.
    #[arg(long, value_name = "LEVEL")]
    pub min_severity: Option<SeverityArg>,

    /// Truncate the printed list per file; does not change the exit code.
    #[arg(long, value_name = "N")]
    pub max_findings: Option<usize>,

    /// Output format.
    #[arg(long, value_name = "FORMAT")]
    pub format: Option<Format>,

    /// Lint markdown block quotes (skipped by default).
    #[arg(long)]
    pub include_quotes: bool,

    /// Do not write the stats log.
    #[arg(long)]
    pub no_stats: bool,

    /// Stats log path (overrides config and default).
    #[arg(long, value_name = "FILE")]
    pub stats_file: Option<PathBuf>,

    /// Files to check; no argument or `-` reads stdin.
    pub files: Vec<String>,
}

#[derive(Clone, Copy, Debug, ValueEnum)]
pub enum SeverityArg {
    Info,
    Warn,
    Error,
}

impl From<SeverityArg> for Severity {
    fn from(value: SeverityArg) -> Self {
        match value {
            SeverityArg::Info => Severity::Info,
            SeverityArg::Warn => Severity::Warn,
            SeverityArg::Error => Severity::Error,
        }
    }
}

enum Exit {
    Ok,
    Findings,
    Usage(String),
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    match run(cli) {
        Exit::Ok => ExitCode::from(0),
        Exit::Findings => ExitCode::from(1),
        Exit::Usage(msg) => {
            eprintln!("slopcheck: {msg}");
            ExitCode::from(2)
        }
    }
}

fn run(cli: Cli) -> Exit {
    let settings = match config::resolve(&cli) {
        Ok(s) => s,
        Err(e) => return Exit::Usage(e),
    };

    let compiled = match config::load_rules(&settings) {
        Ok(r) => r,
        Err(e) => return Exit::Usage(e),
    };

    // Collect inputs in argument order. No FILE argument, or `-`, reads stdin.
    let mut inputs: Vec<(String, String)> = Vec::new();
    let stdin_count = cli.files.iter().filter(|f| f.as_str() == "-").count();
    if stdin_count > 1 {
        return Exit::Usage("stdin (`-`) may appear at most once".to_string());
    }
    if cli.files.is_empty() {
        match read_stdin() {
            Ok(s) => inputs.push(("<stdin>".to_string(), s)),
            Err(e) => return Exit::Usage(e),
        }
    } else {
        for f in &cli.files {
            if f == "-" {
                match read_stdin() {
                    Ok(s) => inputs.push(("<stdin>".to_string(), s)),
                    Err(e) => return Exit::Usage(e),
                }
            } else {
                match std::fs::read_to_string(f) {
                    Ok(s) => inputs.push((f.clone(), s)),
                    Err(e) => return Exit::Usage(format!("cannot read {f}: {e}")),
                }
            }
        }
    }

    let mut stats_log = stats::StatsLog::new(settings.stats_file.clone());
    let mut reports = Vec::new();
    let mut any_findings = false;

    for (name, content) in &inputs {
        let findings =
            slopcheck_core::check_text_with_rules(content, &compiled, settings.include_quotes)
                .findings;
        if settings.stats {
            // Every finding is logged, including those below --min-severity:
            // that is the whole reason the log exists.
            for f in &findings {
                stats_log.record(name, f);
            }
            stats_log.finish();
        }
        let mut kept = Vec::new();
        let mut below = 0usize;
        for f in findings {
            if f.severity >= settings.min_severity {
                kept.push(f);
            } else {
                below += 1;
            }
        }
        if !kept.is_empty() {
            any_findings = true;
        }
        reports.push(FileReport {
            name: name.clone(),
            findings: kept,
            below_threshold: below,
        });
    }

    let exit = if any_findings { 1u8 } else { 0u8 };

    let stdout = std::io::stdout();
    let mut out = stdout.lock();
    let stderr = std::io::stderr();
    let mut err = stderr.lock();
    match settings.format {
        Format::Text => report::print_text(&mut out, &mut err, &reports, settings.max_findings),
        Format::Json => report::print_json(&mut out, &mut err, &reports, exit),
    }
    let _ = out.flush();

    if any_findings {
        Exit::Findings
    } else {
        Exit::Ok
    }
}

fn read_stdin() -> Result<String, String> {
    let mut buf = String::new();
    std::io::stdin()
        .read_to_string(&mut buf)
        .map_err(|e| format!("cannot read stdin: {e}"))?;
    Ok(buf)
}
