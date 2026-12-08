---
name: claudisms
description: Check and rewrite a draft so it is free of Claude-isms (the 128 prose tics in references/), using the slopcheck checker first and then a reading by meaning. Use before publishing or sending any prose written by an LLM, such as a blog post, README, report, review or long message, or when asked to "de-claude", "clean up", "slopcheck" or "tighten" a text.
---

# claudisms

Use this skill to find and remove LLM prose tics from a draft without changing what the draft says.
The tics are listed with examples and fixes in two files:

- `references/items-001-093.md` (published 2026-09-11)
- `references/items-094-128.md` (published 2026-12-08)

`slopcheck` checks 63 of the tics mechanically. A reader has to judge the rest.

## Steps

1. **Make sure slopcheck runs.** Run `slopcheck --version`. If the command is missing, build it from this
   repository: `cargo install --path slopcheck` (needs a Rust toolchain). Always pass the bundled rule file:
   `slopcheck --no-stats --rules <repo>/slopcheck/rules/rules.toml FILE`. Without `--rules`, slopcheck
   looks for `~/.config/slopcheck/rules.toml` instead.
   Check that the rules load with a known positive: `echo 'The table shows a cliff.' | slopcheck --no-stats --rules ...`
   must report `abstraction-agency-pos`. If it reports nothing, the rule file did not load; fix that first.

2. **Read both item files in full**, items 1 to 128, before you read the draft. Read them as rules that the
   draft must follow.

3. **List the draft's facts.** Before you change anything, write a numbered list of every claim, number, name,
   date, version, URL, condition and degree of certainty in the draft. Keep this list next to you.

4. **Run slopcheck** at the lowest level: `slopcheck --no-stats --min-severity info --rules ... FILE`.
   Treat each finding as a candidate. Decide by meaning whether it is a real tic:
   - A tic that the draft quotes as an example stays as it is.
   - A finding in the draft's own prose that matches an item's meaning gets fixed.
   - Some rules are known to be noisy (three-item lists, fragment cadence, one-line paragraphs). Fix those only
     when you find the sentence harder to read because of its shape.

5. **Read the draft against all 128 items.** slopcheck matches words, so it misses most tics. Check every
   sentence for these in particular. The checker catches them only in narrow forms:
   - an inanimate subject doing a human action ("the post counts", "the data shows", "the tool found"), item 21;
   - a contrast pair that corrects no real misconception ("X, not Y"), items 3, 19 and 104;
   - an epigram or summary-tag closer, items 14, 25 and 94;
   - a preframe that announces or grades what the next sentence will say, items 16 and 24;
   - padding words that add a tone ("real", "every", "only", "really"), item 100;
   - a vague quantity where the count exists, item 127.
   Fix each one as its item says.

6. **Check the facts list** against the rewrite. A lost or added fact is an error. A degree of certainty must
   not change: "might fail" must not become "fails", and "can change" must not become "changes".

7. **Reread each revised passage against the original.** An edit can make text worse. Restore the original
   wording where it read better.

8. **Run slopcheck again** and confirm that every remaining finding is a quoted example or a judged false positive.

9. **Blind read (for anything you publish).** Give a fresh reader only the revised text and items 1 to 128, with no
   context from this session. Ask it to list the sentences in the draft's own prose that still match an item. On the day the first list was published, both command-line checkers passed 24 such sentences in it.
   A fresh reader found 21 of them.

## Process rules

- Apply bans by meaning. A word that a rule flags can be right in context.
- For reports and runbooks, write about 80% of the way to Simplified Technical English: one idea per sentence,
  condition before command, active voice, one term per thing, no semicolons.
- When you report the result, say how many sentences you changed, list the facts you were unsure how to keep,
  and give the final slopcheck count with the reason each remaining finding stays.
