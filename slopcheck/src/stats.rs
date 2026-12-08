//! The stats log: one JSONL line per finding, including findings below
//! --min-severity. A stats-log failure must never fail the run or change the
//! exit code: on any write error print one line to stderr and carry on.

use std::fs::{self, File, OpenOptions};
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};

use chrono::{Local, SecondsFormat};

use slopcheck_core::Finding;

pub struct StatsLog {
    path: PathBuf,
    writer: Option<BufWriter<File>>,
    warned: bool,
}

impl StatsLog {
    pub fn new(path: PathBuf) -> StatsLog {
        StatsLog {
            path,
            writer: None,
            warned: false,
        }
    }

    fn open(&mut self) {
        if let Some(dir) = self.path.parent() {
            if let Err(e) = fs::create_dir_all(dir) {
                self.warn(&format!("cannot create stats directory {dir:?}: {e}"));
                return;
            }
        }
        match OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.path)
        {
            Ok(f) => self.writer = Some(BufWriter::new(f)),
            Err(e) => self.warn(&format!(
                "cannot open stats log {}: {e}",
                self.path.display()
            )),
        }
    }

    fn warn(&mut self, msg: &str) {
        if !self.warned {
            self.warned = true;
            eprintln!("slopcheck: stats log disabled for this run ({msg})");
        }
    }

    pub fn record(&mut self, file: &str, f: &Finding) {
        if self.writer.is_none() {
            self.open();
            if self.writer.is_none() {
                return;
            }
        }
        let ts = Local::now().to_rfc3339_opts(SecondsFormat::Secs, false);
        let entry = serde_json::json!({
            "ts": ts,
            "file": file,
            "rule": f.rule,
            "severity": f.severity.as_str(),
            "line": f.line,
            "col": f.col,
        });
        if let Some(w) = self.writer.as_mut() {
            if let Err(e) = writeln!(w, "{entry}") {
                self.warn(&format!("write to {} failed: {e}", self.path.display()));
                self.writer = None;
            }
        }
    }

    pub fn finish(&mut self) {
        if let Some(mut w) = self.writer.take() {
            if let Err(e) = w.flush() {
                self.warn(&format!("flush of {} failed: {e}", self.path.display()));
            }
        }
    }
}

/// The default stats location per spec: ~/.local/cache/slopcheck/slopcheck.jsonl.
/// Deliberately not dirs::cache_dir(), which is ~/Library/Caches on macOS.
pub fn default_stats_path(home: &Path) -> PathBuf {
    home.join(".local/cache/slopcheck/slopcheck.jsonl")
}
