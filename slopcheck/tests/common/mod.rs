//! Shared helpers for the acceptance tests: run the real binary in an
//! isolated environment (fresh HOME / XDG_CONFIG_HOME) so no machine state
//! can leak into results.

use std::path::PathBuf;
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

pub struct Run {
    pub code: i32,
    pub stdout: String,
    #[allow(dead_code)]
    pub stderr: String,
}

#[allow(dead_code)]
pub fn manifest() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn leak(s: String) -> &'static str {
    Box::leak(s.into_boxed_str())
}

#[allow(dead_code)]
pub fn rules_file() -> &'static str {
    leak(
        manifest()
            .join("rules/rules.toml")
            .to_str()
            .unwrap()
            .to_string(),
    )
}

#[allow(dead_code)]
pub fn fixture(name: &str) -> &'static str {
    leak(
        manifest()
            .join("tests/fixtures")
            .join(name)
            .to_str()
            .unwrap()
            .to_string(),
    )
}

#[allow(dead_code)]
pub fn spec_file() -> &'static str {
    leak(manifest().join("SPEC.md").to_str().unwrap().to_string())
}

#[allow(dead_code)]
pub fn tmp_dir(tag: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let d = std::env::temp_dir().join(format!(
        "slopcheck-test-{}-{}-{}",
        std::process::id(),
        tag,
        nanos
    ));
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// Run the binary with isolated HOME/XDG_CONFIG_HOME so the user's real
/// config and rules never influence a test.
#[allow(dead_code)]
pub fn run_iso(args: &[&str], stdin: Option<&str>) -> Run {
    let iso = tmp_dir("env");
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_slopcheck"));
    cmd.args(args)
        .env("XDG_CONFIG_HOME", &iso)
        .env("HOME", &iso)
        .current_dir(&iso);
    let out = match stdin {
        Some(s) => {
            use std::io::Write;
            let mut child = cmd
                .stdin(std::process::Stdio::piped())
                .stdout(std::process::Stdio::piped())
                .stderr(std::process::Stdio::piped())
                .spawn()
                .expect("spawn slopcheck");
            child
                .stdin
                .as_mut()
                .unwrap()
                .write_all(s.as_bytes())
                .unwrap();
            child.wait_with_output().expect("wait for slopcheck")
        }
        None => cmd.output().expect("spawn slopcheck"),
    };
    Run {
        code: out.status.code().unwrap_or(-1),
        stdout: String::from_utf8_lossy(&out.stdout).to_string(),
        stderr: String::from_utf8_lossy(&out.stderr).to_string(),
    }
}

/// Run with the shipped rules file, no stats writing.
#[allow(dead_code)]
pub fn run_quiet(args: &[&str], stdin: Option<&str>) -> Run {
    let mut full: Vec<&str> = vec!["--rules", &rules_file(), "--no-stats"];
    full.extend_from_slice(args);
    run_iso(&full, stdin)
}
