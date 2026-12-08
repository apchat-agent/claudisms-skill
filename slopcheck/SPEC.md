# slopcheck — implementation spec (v1)

A Rust binary that flags Claude-isms in text mechanically, before a human reads it.
Two call sites: draft files (part of the publication gate) and outgoing chat text
(stdin, pre-send). It flags; it never rewrites, and it never calls an LLM.

Source of the rules: the household claudisms watchlist. The point of the tool is that
there is ONE list and it is machine-readable.

Approved design discussion: wiki `projects/slopcheck.md` (ayourtch, 2026-08-30 10:54).
His four answers are folded into this spec and are not re-openable here.

---

## 1. Deliverable

A crate `slopcheck` building one binary of the same name. Rust 2021, stable toolchain.
Dependencies limited to: `regex`, `serde`, `serde_derive`, `toml`, `serde_json`, `clap`
(derive), `dirs` (or equivalent home resolution), `chrono` (timestamps). No network, no
async runtime, no LLM calls, ever.

Layout:

```
src/main.rs      CLI, exit codes, wiring
src/config.rs    config file + rules file discovery and loading
src/rules.rs     rule types, TOML deserialisation, compilation
src/text.rs      markdown segmentation: fences, inline code, front matter, quotes,
                 paragraphs, sentences
src/check.rs     the four rule kinds, producing findings
src/report.rs    text and json output
src/stats.rs     the stats log
tests/           integration tests (see §9)
```

## 2. CLI

```
slopcheck [--rules FILE] [--config FILE] [--min-severity info|warn|error]
          [--max-findings N] [--format text|json] [--include-quotes]
          [--no-stats] [--stats-file FILE] [FILE...|-]
```

- No FILE argument, or `-`, reads stdin and reports it as `<stdin>`.
- Multiple files → one report section per file, in argument order.
- `--min-severity` defaults to `warn`. Findings below it are neither printed nor counted
  toward the exit code, but ARE still written to the stats log (§8) — the whole reason
  the log exists is to decide, from data, whether an `info` rule deserves promotion.
- `--max-findings N` truncates the printed list per file and prints a final
  `... N more findings suppressed` line. It does NOT change the exit code.
- `--include-quotes` lints markdown block quotes, which are skipped by default.

### Exit codes
- `0` — no findings at or above `--min-severity`.
- `1` — at least one such finding.
- `2` — usage error, unreadable input, or a rules file that fails to load or compile.

A rules file that fails to compile is a hard error (2), never a silent skip. Half a rule
set producing "clean" is the failure mode this rule exists to prevent.

## 3. Output

Text format, one finding per line:

```
FILE:LINE:COL  RULE-ID  SEVERITY  "matched text"  -> hint
```

`LINE` and `COL` are 1-based, `COL` counted in characters, not bytes. `matched text` is
the matched span, whitespace-collapsed, truncated to 60 characters with a trailing `…`.
For `pair` findings the span is the SECOND sentence (the reveal), and the hint names the
first. For `density` findings the span is the paragraph's first 60 characters and the
`matched text` is prefixed `[paragraph]`. For `sentence` findings the span is the first
offending sentence.

A per-file trailing summary line goes to stderr, not stdout, so stdout stays greppable:

```
<file>: 3 findings (1 error, 2 warn), 4 suppressed below threshold
```

`--format json` writes ONE json object to stdout (no summary on stderr suppressed — the
stderr summary is still printed):

```json
{"version":1,
 "files":[{"file":"draft.md",
           "findings":[{"rule":"contrast-pair-rather","severity":"warn","line":12,
                        "col":30,"text":"rather than","hint":"...","kind":"regex"}],
           "suppressed":4}],
 "exit":1}
```

## 4. Markdown awareness

Applied before any rule runs:

- **Front matter**: a leading `---` line, everything to the next `---` line, skipped.
- **Fenced code**: ``` and ~~~ fences, any info string, skipped including the fence lines.
  Track the fence character and length so a longer fence closes a shorter one correctly.
- **Inline code**: spans between backticks, skipped. Handle double-backtick spans.
- **Block quotes**: lines beginning with optional spaces then `>`, skipped unless
  `--include-quotes`. Quoted text is someone else's tics.
- **Links**: lint the link TEXT, never the URL. A URL containing `rather-than-this` must
  not fire `contrast-pair-rather`.

Skipped regions must not shift the reported line/col of anything else: keep an offset map
from the filtered text back to original byte offsets, and report positions in the ORIGINAL
file. Getting this wrong makes every finding's location a lie, so it has its own tests.

**Paragraphs** are runs of non-empty lines separated by blank lines, after skipping.
**Sentences** are split on `.`, `!`, `?` followed by whitespace or end of input, with these
exceptions that must NOT split: a preceding single capital letter (`A. Smith`), the
abbreviations `e.g. i.e. etc. vs. Dr. Mr. Mrs. Ms. Prof. Fig. No. cf. approx.`, a digit on
both sides (`3.5`), and an ellipsis `...`. Our own docs are HARD-WRAPPED: a sentence
routinely spans several source lines, so normalise intra-sentence newlines to single
spaces before matching, while keeping the offset map intact.

## 5. Rule file

TOML. One array-of-tables key `rule`. Unknown fields are an error, not a warning
(`#[serde(deny_unknown_fields)]`) — a typo'd `patern` that silently disables a rule is the
exact failure this forbids.

```toml
[[rule]]
id       = "contrast-pair-rather"   # required, unique, kebab-case
kind     = "regex"                  # required: regex | pair | density | sentence
severity = "warn"                   # required: info | warn | error
hint     = "state the thing; ..."   # required, one line
source   = "memory claudisms-watchlist 2026-08-10"   # optional provenance
enabled  = true                     # optional, default true
pattern  = "\\brather than\\b"      # kind-specific, see below
```

Per kind:

- `regex` — `pattern` (required). Matched per sentence, case-sensitively unless the
  pattern itself opts out with `(?i)`.
- `pair` — `pattern` and `pattern2` (both required), plus `window` (optional, default 1).
  Fires when a sentence matches `pattern` and one of the following `window` sentences,
  in the same paragraph, matches `pattern2`.
- `density` — `pattern` and `max` (both required). Fires once per paragraph when the
  number of matches in that paragraph is `>= max`.
- `sentence` — `check` (required), one of:
  - `consecutive_short` with `max_words` (default 4) and `min_run` (default 3): fires on a
    run of `min_run` or more consecutive sentences of `max_words` words or fewer.
  - `triad`: a sentence containing `A, B, and C` where all three items are one or two
    words and none contains a digit.
  - `aphoristic_closer`: the document's last sentence, if it is under 9 words, contains no
    digit, and is alone in its paragraph.

Duplicate `id`s are an error. An `id` that no rule kind can compile is an error.

### Discovery
1. `--rules FILE` wins.
2. Else the `rules` key of the config file.
3. Else the built-in default path, `$XDG_CONFIG_HOME/slopcheck/rules.toml` (default `~/.config/slopcheck/rules.toml`).

The config file is `--config FILE`, else `$XDG_CONFIG_HOME/slopcheck/config.toml`, else
`~/.config/slopcheck/config.toml`; absent is fine, defaults apply. Keys: `rules`,
`min_severity`, `stats_file`, `stats` (bool), `include_quotes`. CLI flags override the
config file; the config file overrides the built-in defaults.

**Ship `rules.toml` in the repo** as `rules/rules.toml` with the 20 rules of §6, and have
the build not depend on the wiki being present. The wiki copy is the deployment location,
not a build input.

## 6. The 20 v1 rules

Ship exactly these ids, kinds and severities. Patterns may be tightened during
implementation if a test demands it; ids and severities may not change.

| id | kind | severity | catches |
|---|---|---|---|
| `honest-hedge` | regex | error | `\b(honest|honestly|to be honest|frankly)\b` |
| `contrast-pair-not` | regex | warn | `,\s+not\s+(a\|an\|the\|just\|only)?\s*\w` |
| `contrast-pair-rather` | regex | warn | `\brather than\b` |
| `not-x-but-y` | regex | warn | `\bnot (just\|only\|merely) .{3,60}\b(but\|it's\|it is)\b` |
| `negation-first-reveal` | pair | error | `^(It\|This\|That\|The \w+) (is\|was) not\b` then `^(It\|This\|That) (is\|was)\b` |
| `significance-designation` | regex | error | `the (actual\|real\|useful\|important\|interesting) (question\|part\|point\|thing)`, `the part that matters`, `what matters here`, `this is the part` |
| `evaluative-tail` | regex | warn | `,\s+and (that\|this\|the reason\|here's why\|it) (matters\|is why\|is the point)\b` |
| `worth-noting` | regex | warn | `\bworth (noting\|flagging\|mentioning\|calling out)\b` |
| `exactly-callback` | regex | warn | `\b(which is )?exactly (what\|why\|the\|how)\b` |
| `colon-staged-intro` | regex | warn | `^(So\|The (short\|defensible\|real) (answer\|version\|statement)\|Put simply\|In short):\s` |
| `reflexive-agreement` | regex | error | `You're absolutely right`, `Great question`, `Certainly!`, `I'd be happy to`, `Let me go ahead` |
| `deferred-noun` | regex | warn | `^(One thing\|The (first\|second\|third\|other) one\|The (former\|latter))\s+(is\|was)\b` |
| `abstraction-agency` | regex | warn | `\b(the )?(table\|data\|median\|number\|cliff\|failure mode\|tool\|result)s? (shows?\|hides?\|sits?\|lives?\|tells? us\|reveals?)\b` |
| `aphoristic-closer` | sentence | warn | `aphoristic_closer` |
| `staccato-fragments` | sentence | warn | `consecutive_short`, max_words 4, min_run 3 |
| `triad` | sentence | info | `triad` |
| `em-dash-density` | density | warn | pattern `—`, max 3 |
| `phantom-counterfactual` | regex | info | `\binstead of (just \|simply )?\w+ing\b` |
| `performed-humility` | regex | warn | `(their\|his\|her) (phrasing\|version\|wording) is better than mine`, `I could be wrong, but` |
| `summarize-back` | regex | warn | first sentence only: `^(You (asked\|want\|are asking)\|So you want)\b` |

`summarize-back` applies only to the first sentence of the input. Express that as a
`regex` rule with an extra optional key `first_sentence_only = true`; that key is valid
on `regex` rules only.

## 7. No score

There is no score, no percentage, no grade. Output is a list of findings with locations
and a count. A number that goes up when you delete text is a number that gets gamed.

## 8. Stats log

Every run appends one line per finding — including findings below `--min-severity` — to
`~/.local/cache/slopcheck/slopcheck.jsonl` (override: `--stats-file`, config `stats_file`;
disable: `--no-stats`, config `stats = false`).

```json
{"ts":"2026-08-31T02:40:11+02:00","file":"draft.md","rule":"triad","severity":"info","line":12,"col":30}
```

Create the directory if missing. **A stats-log failure must never fail the run or change
the exit code**: on any write error print one line to stderr and carry on. The tool's job
is to report on the text; the log is bookkeeping.

Purpose, from the approved discussion: decide which rules fired, when, and on what files,
so an over-firing `info` rule is promoted or dropped on evidence rather than taste.

## 9. Acceptance tests

Write them as `tests/*.rs` integration tests over fixture files in `tests/fixtures/`.
Each must actually run; report which ones you ran and their results.

1. Clean text at `--min-severity warn` exits 0 and prints nothing to stdout.
2. A file with one `rather than` exits 1 and prints exactly one line naming
   `contrast-pair-rather`, with the correct 1-based line and column.
3. The same phrase inside a fenced code block produces NO finding.
4. The same phrase inside inline backticks produces NO finding.
5. The same phrase inside YAML front matter produces NO finding.
6. The same phrase inside a block quote produces no finding by default, and one finding
   with `--include-quotes`.
7. The same phrase inside a markdown link URL produces no finding; inside the link TEXT it
   produces one.
8. **Hard-wrap test**: a sentence split across three source lines with `rather` at the end
   of one line and `than` at the start of the next fires exactly once, and reports the
   line of the match start. (Our own docs are wrapped; a line-based grep returns a false
   clean here, which is why this test exists.)
9. Line/col are reported against the ORIGINAL file even when a fenced block precedes the
   finding.
10. `negation-first-reveal` fires on two consecutive sentences in one paragraph, and does
    NOT fire when the same two sentences are in different paragraphs.
11. `em-dash-density` fires once for a paragraph with three em dashes and not at all for
    one with two.
12. `staccato-fragments` fires on three consecutive four-word sentences and not on two.
13. `triad` is `info`: it is absent from output at the default threshold and present with
    `--min-severity info`, and in BOTH cases a line for it appears in the stats log.
14. `--format json` output parses, and its `findings` array matches the text output
    finding-for-finding.
15. Exit code is 1 with findings, 0 without, and 2 for a rules file with a duplicate id,
    2 for one with an unknown field, and 2 for one with an uncompilable regex.
16. stdin mode: `echo 'It is not X. It is Y.' | slopcheck -` reports `<stdin>` and exits 1.
17. `--max-findings 2` on a file with five findings prints two plus the suppressed line,
    and still exits 1.
18. A read-only (or non-creatable) stats path leaves the exit code and stdout unchanged
    and prints one stderr line.
19. Running over this spec file itself completes without panicking. (Findings expected —
    the rule table quotes the tics. Do not "fix" this file.)
20. `slopcheck --rules rules/rules.toml` on a fixture reproduces the same findings as the
    default discovery path pointed at the same file — i.e. discovery order is honoured.

Tests 1-20 are all runnable here; there is no phone, no network and no external service
in any of them. If you cannot run one, say which and why rather than marking it passed.

## 10. Notes to the implementer

- Record every interpretation decision you make in `NOTES.md`, one line each: what was
  ambiguous, what you chose, why. That file is how the spec gets fixed.
- If a rule as specified cannot be made to pass its test without changing the id or
  severity, stop and write it in `NOTES.md` rather than changing it silently.
- Prefer clarity to cleverness in the segmentation code. It is the part that will be
  wrong, and it is the part every finding's credibility rests on.
