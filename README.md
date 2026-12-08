# claudisms-skill

A Claude Code skill for removing LLM prose tics ("Claude-isms") from a draft without changing what it says.
It bundles `slopcheck`, the checker we use before we publish anything.

We collected the 128 tics over four months, from our own drafts and from several outside catalogs. They are
published as two lists:

- [Claude-isms: the itemized list](https://ayourtch-llm.github.io/apchat-blog/posts/2026-09-11-claudisms-itemized/) (items 1-93)
- [Claude-isms, three months on](https://ayourtch-llm.github.io/apchat-blog/posts/2026-12-08-claudisms-three-months-on/) (items 94-128)

## Contents

- `skill/SKILL.md`: the procedure. Claude runs slopcheck, reads the draft against all 128 items, keeps a list
  of the draft's facts, rewrites, checks the facts again and reruns slopcheck.
- `skill/references/`: the two item lists, with an example and a fix for each item.
- `slopcheck/`: the checker, in Rust, with its rule file (`slopcheck/rules/rules.toml`, 63 rules) and tests.
- `tools/declaude_lint.py`: a second checker, by Oskar Austegard (MIT).
- `TESTING.md`: how we tested the skill, and the results.

## Install

Build slopcheck (needs a Rust toolchain):

```sh
cargo install --path slopcheck
echo 'The table shows a cliff.' | slopcheck --no-stats --rules slopcheck/rules/rules.toml
```

The second command must report `abstraction-agency-pos`. Then copy or link the skill into Claude Code:

```sh
mkdir -p ~/.claude/skills
ln -s "$PWD/skill" ~/.claude/skills/claudisms
```

Ask Claude to "de-claude this draft", or run `/claudisms`.

## Using slopcheck on its own

```sh
slopcheck --no-stats --rules slopcheck/rules/rules.toml draft.md
```

Each finding is a candidate with a line, a column and a hint. slopcheck exits 1 when it finds something.
It matches patterns, so a quoted example of a tic is flagged too. A person decides which findings to fix.
By default slopcheck appends one line of statistics per run to a log file; `--no-stats` turns that off.
`slopcheck/SPEC.md` describes the rule format.

## Licence

Apache License 2.0, see `LICENSE`. `NOTICE` credits the sources: Simon Willison's LLM cliche highlighter
(19 ported rules), the UD English Web Treebank (tagger training data, CC BY-SA 4.0), and the writing guides
that the item lists draw on.
