---
name: claudisms
description: Check and rewrite a draft so it is free of Claude-isms (the 128 prose tics in references/), using the slopcheck checker first and then a reading by meaning. Use before publishing or sending any prose written by an LLM, such as a blog post, README, report, review or long message, or when asked to "de-claude", "clean up", "slopcheck" or "tighten" a text.
---

# claudisms

Use this skill to find and remove LLM prose tics from a draft without changing what the draft says.
The tics are listed with examples and fixes in two files, in the same directory as this file:

- `references/items-001-093.md` (published 2026-09-11)
- `references/items-094-128.md` (published 2026-12-08)

`slopcheck` checks some of the tics mechanically, with 63 rules. A reader has to judge the rest, so read all
128 items whatever the checker reports.

In the commands below, `REPO` is the directory that contains this skill's `skill/` directory (the parent of
the directory this file is in). `RULES` is `REPO/slopcheck/rules/rules.toml`.

## Steps

1. **Make sure the checkers run.**
   - Run `slopcheck --version`. If the command is missing, build it: `cargo install --path REPO/slopcheck`
     (needs a Rust toolchain).
   - Always pass the bundled rule file: `slopcheck --no-stats --rules RULES FILE`. Without `--rules`,
     slopcheck looks for `~/.config/slopcheck/rules.toml` instead.
   - Check that the rules load: `echo 'The table shows a cliff.' | slopcheck --no-stats --rules RULES` must
     list `abstraction-agency-pos`. Other findings on that line are fine. slopcheck exits 1 whenever it finds
     something, so exit 1 here is the expected result. If `abstraction-agency-pos` is missing, the rule file
     did not load. Fix that before you go on.
   - `python3 REPO/tools/declaude_lint.py --skip-quoted FILE` is a second, independent checker (MIT, by
     Oskar Austegard). Use it if Python 3 is available. Its output refers to `references/register.md` in its
     own upstream skill. Here, use items 1 to 128 instead.

2. **Read both item files in full**, items 1 to 128, before you read the draft. Read them as rules that the
   draft must follow.

3. **List the draft's facts.** Before you change anything, write a numbered list of every claim, number, name,
   date, version, URL, condition and degree of certainty in the draft. Keep this list next to you.

4. **Run the checkers** at the lowest level: `slopcheck --no-stats --min-severity info --rules RULES FILE`,
   then `python3 REPO/tools/declaude_lint.py --skip-quoted FILE`. Treat each finding as a candidate and decide by meaning:
   - A tic that the draft quotes as an example stays as it is.
   - A match that the item's own text allows stays. Item 3, for example, allows a contrast that corrects
     a reading the reader is likely to hold.
   - Any other finding in the draft's own prose gets fixed.
   - Sentence length: item 83 sets the limit (25 words for description, 20 for procedures). The limit
     covers the author's own words. Do not count a quotation that must stay unchanged. slopcheck's
     `long-sentence` rule fires only above 35 words, so it catches the worst cases, and you check the rest.
   - Three rules flag shapes that are often fine: `triad` (a real list can have three items),
     `staccato-fragments` and `em-dash-density`. Fix those when the sentence would read more clearly
     without the shape. Example: "fast, cheap, and simple" in a sales line is a tic, while "char signedness,
     long double size and inline asm" is a list of three real differences.

5. **Read the draft against all 128 items.** slopcheck matches words, so it misses most tics. Check every
   sentence for these in particular. The checker catches them only in narrow forms:
   - an inanimate subject doing a human action ("the post counts", "the data shows", "the tool found"), item 21;
   - a contrast pair that corrects no real misconception ("X, not Y"), items 3, 19 and 104;
   - an epigram or summary-tag closer, items 14, 25 and 94;
   - a preframe that announces or grades what the next sentence will say, items 16 and 24;
   - padding words that add a tone ("real", "every", "only", "really"), item 100;
   - a vague quantity where the count exists, item 127.
   Fix each one as its item says.

   How much to change:
   - Change only the sentences that match an item or break a process rule below. Leave every other
     sentence word for word.
   - Make the smallest edit that removes the tic. Do not rewrite a paragraph to fix one phrase.
   - Do not split sentences just to make them short. Readers take a run of short flat statements for
     machine writing too (compare item 26). Split a sentence only when it is over the item 83 limit.
   - A contrast pair split into two sentences ("These are not defects. They are a map.") is still a
     contrast pair. Fix the shape. Changing the punctuation is not enough.

   What stays unchanged:
   - Code blocks, commands, file names, log lines and error messages, character for character.
   - Quoted text from someone else.
   - The author's voice: keep "I" and "we" as the draft uses them.

6. **Check the facts list** against the rewrite, and compare each changed sentence with the sentence it
   replaced: they must mean the same thing. A reworded sentence can make a new claim that the draft never
   made (in one test, "the 13x outlier is the answer" became "bfd is the selection", which the draft's own
   appendix contradicts). A lost or added fact is an error. A degree of certainty must
   not change: "might fail" must not become "fails", and "can change" must not become "changes".
   If the only sentence that carries a fact is a tic (for example a summary-tag closer that holds the one
   number), keep the fact and move it into a plain sentence. Do not delete it with the tic.
   If the draft contradicts itself, keep both statements and report the contradiction to the author.

7. **Reread each revised passage against the original.** An edit can make text worse. Restore the original
   wording where it read better.

8. **Run the checkers again, and repeat steps 4 to 7 on what you changed.** New sentences often bring new
   tics, especially inanimate subjects. Stop when every remaining finding is one of these:
   - a quoted example;
   - a match that the item's own text allows;
   - a false positive (say why).
   A structural finding (fragment cadence, density) can come from how the checker splits the text. Copy the
   flagged passage into a file of its own and check it again. If the finding does not come back there,
   count it as a false positive and say so.

9. **Blind read, for anything you publish or send, and for test runs of this skill.** Do this step even when the
   rewrite already passes both checkers. In one test the reader still preferred the original, and the agent
   had to undo three edits. Give a fresh reader only the revised text and items 1 to 128,
   with no context from this session. Ask it to list each sentence in the draft's own prose that still
   matches an item, with the item number. Fix the ones you agree with, then run steps 6 to 8 again.
   Also give a second fresh reader the original and the rewrite, labelled X and Y in random order, and ask
   which reads better and why. If it prefers the original, the rewrite changed too much: go back to the
   original and make only the edits from steps 4 and 5 that the reader did not object to.
   This step finds what the checkers miss. When we published the first list, both command-line checkers
   and a general review agent passed 24 such sentences in it, and a fresh reader found 21 of them.

## Process rules

- Apply bans by meaning. A word that a rule flags can be right in context.
- For reports, runbooks and the procedure parts of any text, write about 80% of the way to Simplified
  Technical English: one idea per sentence, condition before command, active voice, one term per thing,
  no semicolons. Chat messages and blog prose follow the 128 items only, so a semicolon there can stay.
- When you report the result, give:
  - how many sentences you changed;
  - the facts you were unsure how to keep, and any contradictions you found in the draft;
  - the final checker counts, with the reason each remaining finding stays.
  - the output of `slopcheck --version`, so a reader can see which build produced the counts.
