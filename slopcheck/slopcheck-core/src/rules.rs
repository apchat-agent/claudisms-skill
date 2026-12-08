use std::collections::HashSet;

use regex::Regex;
use serde_derive::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    Info,
    Warn,
    Error,
}

impl Severity {
    pub fn as_str(self) -> &'static str {
        match self {
            Severity::Info => "info",
            Severity::Warn => "warn",
            Severity::Error => "error",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Regex,
    Pair,
    Density,
    Sentence,
    Agency,
    Preframe,
}

impl Kind {
    pub fn as_str(self) -> &'static str {
        match self {
            Kind::Regex => "regex",
            Kind::Pair => "pair",
            Kind::Density => "density",
            Kind::Sentence => "sentence",
            Kind::Agency => "agency",
            Kind::Preframe => "preframe",
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawRule {
    id: String,
    kind: String,
    severity: Severity,
    hint: String,
    // Accepted per spec (optional provenance); carried, never interpreted.
    #[allow(dead_code)]
    source: Option<String>,
    enabled: Option<bool>,
    exclude: Option<String>,
    pattern: Option<String>,
    pattern2: Option<String>,
    window: Option<usize>,
    max: Option<usize>,
    check: Option<String>,
    max_words: Option<usize>,
    min_run: Option<usize>,
    first_sentence_only: Option<bool>,
    animate: Option<Vec<String>>,
    verbs: Option<Vec<String>>,
    work_nouns: Option<Vec<String>>,
    eval_words: Option<Vec<String>>,
    max_gap: Option<usize>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawRules {
    rule: Vec<RawRule>,
}

pub enum Compiled {
    Regex {
        re: Regex,
        first_sentence_only: bool,
    },
    Pair {
        re1: Regex,
        re2: Regex,
        window: usize,
    },
    Density {
        re: Regex,
        max: usize,
    },
    ConsecutiveShort {
        max_words: usize,
        min_run: usize,
    },
    LongSentence {
        max_words: usize,
    },
    Triad {
        re: Regex,
    },
    AphoristicCloser,
    Agency {
        animate: HashSet<String>,
        verbs: HashSet<String>,
    },
    Preframe {
        work_nouns: HashSet<String>,
        eval_words: HashSet<String>,
        max_gap: usize,
    },
}

pub struct Rule {
    pub id: String,
    pub severity: Severity,
    pub hint: String,
    pub kind: Kind,
    pub enabled: bool,
    // Valid on every kind: a finding whose sentence matches is dropped.
    pub exclude: Option<Regex>,
    pub compiled: Compiled,
}

/// A validated, compiled ruleset. It owns no external resources and can be
/// reused for multiple documents.
pub struct Rules {
    rules: Vec<Rule>,
}

impl Rules {
    /// Parse and compile a TOML rules snapshot supplied by the caller.
    pub fn from_toml(text: &str) -> Result<Self, String> {
        let raw: RawRules =
            toml::from_str(text).map_err(|e| format!("cannot parse rules TOML: {e}"))?;
        let mut seen = HashSet::new();
        let mut rules = Vec::with_capacity(raw.rule.len());
        for r in raw.rule {
            if !seen.insert(r.id.clone()) {
                return Err(format!("duplicate rule id `{}`", r.id));
            }
            rules.push(compile(r)?);
        }
        Ok(Self { rules })
    }

    /// Merge another validated ruleset, rejecting duplicate rule ids.
    pub fn merge(mut self, other: Self) -> Result<Self, String> {
        let mut ids: HashSet<String> = self.rules.iter().map(|rule| rule.id.clone()).collect();
        for rule in other.rules {
            if !ids.insert(rule.id.clone()) {
                return Err(format!("duplicate rule id `{}`", rule.id));
            }
            self.rules.push(rule);
        }
        Ok(self)
    }

    pub fn as_slice(&self) -> &[Rule] {
        &self.rules
    }
}

/// `A, B, and C` candidate: each item is one or two letters-only words
/// (apostrophes and inner hyphens allowed), so digit-bearing items never match
/// and "none contains a digit" holds structurally. Validated further in check.rs.
const TRIAD_PATTERN: &str = "([A-Za-z][A-Za-z'\\u{2019}-]*(?: [A-Za-z][A-Za-z'\\u{2019}-]*)?), \
([A-Za-z][A-Za-z'\\u{2019}-]*(?: [A-Za-z][A-Za-z'\\u{2019}-]*)?),? and \
([A-Za-z][A-Za-z'\\u{2019}-]*(?: [A-Za-z][A-Za-z'\\u{2019}-]*)?)";

fn err_rule(id: &str, msg: &str) -> String {
    format!("rule `{id}`: {msg}")
}

fn compile(mut raw: RawRule) -> Result<Rule, String> {
    let id = raw.id.clone();
    let kind = match raw.kind.as_str() {
        "regex" => Kind::Regex,
        "pair" => Kind::Pair,
        "density" => Kind::Density,
        "sentence" => Kind::Sentence,
        "agency" => Kind::Agency,
        "preframe" => Kind::Preframe,
        other => return Err(err_rule(&id, &format!("unknown kind `{other}`"))),
    };
    let enabled = raw.enabled.unwrap_or(true);
    let first = raw.first_sentence_only.take();
    let hint = std::mem::take(&mut raw.hint);

    // Keys that do not belong to the rule's kind are an error — same philosophy
    // as deny_unknown_fields: a silently ignored key is a silently wrong rule.
    let belong = |ok: &[&str]| -> Result<(), String> {
        let candidates: [(&str, bool, &str); 13] = [
            ("pattern", raw.pattern.is_some(), "regex|pair|density"),
            ("pattern2", raw.pattern2.is_some(), "pair"),
            ("window", raw.window.is_some(), "pair"),
            ("max", raw.max.is_some(), "density"),
            ("check", raw.check.is_some(), "sentence"),
            ("max_words", raw.max_words.is_some(), "sentence"),
            ("min_run", raw.min_run.is_some(), "sentence"),
            ("first_sentence_only", first.is_some(), "regex"),
            ("animate", raw.animate.is_some(), "agency"),
            ("verbs", raw.verbs.is_some(), "agency"),
            ("work_nouns", raw.work_nouns.is_some(), "preframe"),
            ("eval_words", raw.eval_words.is_some(), "preframe"),
            ("max_gap", raw.max_gap.is_some(), "preframe"),
        ];
        for (name, present, kinds) in candidates {
            if present && !ok.contains(&name) {
                return Err(err_rule(
                    &id,
                    &format!(
                        "`{name}` is not valid for kind `{}` (valid on: {kinds})",
                        kind.as_str()
                    ),
                ));
            }
        }
        Ok(())
    };

    let need_pattern = |v: &Option<String>, name: &str| -> Result<String, String> {
        v.clone().ok_or_else(|| {
            err_rule(
                &id,
                &format!("`{name}` is required for kind `{}`", kind.as_str()),
            )
        })
    };

    let compiled = match kind {
        Kind::Regex => {
            belong(&["pattern", "first_sentence_only"])?;
            let pat = need_pattern(&raw.pattern, "pattern")?;
            let re = Regex::new(&pat).map_err(|e| err_rule(&id, &format!("bad pattern: {e}")))?;
            Compiled::Regex {
                re,
                first_sentence_only: first.unwrap_or(false),
            }
        }
        Kind::Pair => {
            belong(&["pattern", "pattern2", "window"])?;
            let p1 = need_pattern(&raw.pattern, "pattern")?;
            let p2 = need_pattern(&raw.pattern2, "pattern2")?;
            if let Some(w) = raw.window {
                if w == 0 {
                    return Err(err_rule(&id, "`window` must be at least 1"));
                }
            }
            let window = raw.window.unwrap_or(1);
            let re1 = Regex::new(&p1).map_err(|e| err_rule(&id, &format!("bad pattern: {e}")))?;
            let re2 = Regex::new(&p2).map_err(|e| err_rule(&id, &format!("bad pattern2: {e}")))?;
            Compiled::Pair { re1, re2, window }
        }
        Kind::Density => {
            belong(&["pattern", "max"])?;
            let pat = need_pattern(&raw.pattern, "pattern")?;
            let max = raw
                .max
                .ok_or_else(|| err_rule(&id, "`max` is required for kind `density`"))?;
            if max == 0 {
                return Err(err_rule(&id, "`max` must be at least 1"));
            }
            let re = Regex::new(&pat).map_err(|e| err_rule(&id, &format!("bad pattern: {e}")))?;
            Compiled::Density { re, max }
        }
        Kind::Sentence => {
            belong(&["check", "max_words", "min_run"])?;
            let check = raw
                .check
                .clone()
                .ok_or_else(|| err_rule(&id, "`check` is required for kind `sentence`"))?;
            match check.as_str() {
                "consecutive_short" => {
                    let max_words = raw.max_words.unwrap_or(4);
                    let min_run = raw.min_run.unwrap_or(3);
                    if max_words == 0 {
                        return Err(err_rule(&id, "`max_words` must be at least 1"));
                    }
                    if min_run == 0 {
                        return Err(err_rule(&id, "`min_run` must be at least 1"));
                    }
                    Compiled::ConsecutiveShort { max_words, min_run }
                }
                "long_sentence" => {
                    let max_words = raw.max_words.ok_or_else(|| {
                        err_rule(
                            &id,
                            "`max_words` is required for sentence check `long_sentence`",
                        )
                    })?;
                    if max_words == 0 {
                        return Err(err_rule(&id, "`max_words` must be at least 1"));
                    }
                    Compiled::LongSentence { max_words }
                }
                "triad" => {
                    let re = Regex::new(TRIAD_PATTERN)
                        .map_err(|e| err_rule(&id, &format!("internal triad pattern: {e}")))?;
                    Compiled::Triad { re }
                }
                "aphoristic_closer" => Compiled::AphoristicCloser,
            other => {
                    return Err(err_rule(
                        &id,
                        &format!("unknown sentence check `{other}` (expected consecutive_short, long_sentence, triad, aphoristic_closer)"),
                    ))
                }
            }
        }
        Kind::Agency => {
            belong(&["animate", "verbs"])?;
            let animate = word_set(
                raw.animate
                    .take()
                    .ok_or_else(|| err_rule(&id, "`animate` is required for kind `agency`"))?,
                &id,
                "animate",
            )?;
            let verbs = word_set(
                raw.verbs
                    .take()
                    .ok_or_else(|| err_rule(&id, "`verbs` is required for kind `agency`"))?,
                &id,
                "verbs",
            )?;
            Compiled::Agency { animate, verbs }
        }
        Kind::Preframe => {
            belong(&["work_nouns", "eval_words", "max_gap"])?;
            let work_nouns = word_set(
                raw.work_nouns
                    .take()
                    .ok_or_else(|| err_rule(&id, "`work_nouns` is required for kind `preframe`"))?,
                &id,
                "work_nouns",
            )?;
            let eval_words = word_set(
                raw.eval_words
                    .take()
                    .ok_or_else(|| err_rule(&id, "`eval_words` is required for kind `preframe`"))?,
                &id,
                "eval_words",
            )?;
            let max_gap = raw.max_gap.unwrap_or(3);
            Compiled::Preframe {
                work_nouns,
                eval_words,
                max_gap,
            }
        }
    };

    if !kebab_case(&id) {
        return Err(err_rule(
            &id,
            "id must be kebab-case (lowercase letters/digits separated by single hyphens)",
        ));
    }

    let exclude = match &raw.exclude {
        Some(pat) => {
            Some(Regex::new(pat).map_err(|e| err_rule(&id, &format!("bad exclude: {e}")))?)
        }
        None => None,
    };
    Ok(Rule {
        id,
        severity: raw.severity,
        hint,
        kind,
        enabled,
        exclude,
        compiled,
    })
}

fn word_set(words: Vec<String>, id: &str, field: &str) -> Result<HashSet<String>, String> {
    if words.is_empty() {
        return Err(err_rule(
            id,
            &format!("`{field}` must contain at least one word"),
        ));
    }
    let mut set = HashSet::with_capacity(words.len());
    for word in words {
        let normalized = word.trim().to_lowercase();
        if normalized.is_empty() || normalized.chars().any(char::is_whitespace) {
            return Err(err_rule(
                id,
                &format!("`{field}` entries must be non-empty single words"),
            ));
        }
        set.insert(normalized);
    }
    Ok(set)
}

fn kebab_case(id: &str) -> bool {
    !id.is_empty()
        && id.split('-').all(|part| {
            !part.is_empty()
                && part
                    .chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
        })
}
