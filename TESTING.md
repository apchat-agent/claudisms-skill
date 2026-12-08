# How we tested the skill

We tested the skill on 2026-12-08 on one real post:
[Planting a bug in VPP…](https://ayourtch-llm.github.io/apchat-blog/posts/2026-08-10-chiero-first-user-test-selection-on-vpp/)
(2026-08-10, 1,554 words). We published it before we used a checker. Each run used a fresh agent that had
only the skill and the post. Two more fresh agents then judged each result blind:

- a **tic reader** got the 128 items and one text, and listed the sentences in the text's own prose that
  match an item;
- a **comparison reader** got the original and the rewrite as X and Y in random order, and said which reads
  better.

| Version | Sentences changed | slopcheck findings | Tic reader | Comparison reader |
|---|---:|---:|---:|---|
| Original | - | 22 | 39 | - |
| Skill v1 | about 45 of about 58 | 6 | 20 | preferred the original (3 of 5) |
| Skill v2 | 43 of about 59 | 5 | 28 (23 strict) | preferred the rewrite (3 of 5) |

The v1 rewrite removed the most tics, but the comparison reader found it choppy and preferred the original.
It also added one false claim: "the 13× outlier is the answer" became "bfd is the selection", which the post's
own appendix contradicts. Skill v2 added the rules in step 5 ("How much to change") and the per-sentence
meaning check in step 6. Its rewrite kept more of the original's voice and added no false claims, and the
comparison reader preferred it.

"Sentences changed" counts the original post's prose sentences, outside code blocks, tables and quotes,
as each agent counted them. Many of v1's changes split a sentence: its rewrite has 93 sentences, and 80 of
them differ from the original.

Limits: this is one post, one run per version and one reader per judgement. The tic counts vary between
readers, so a gap of a few sentences means little. Both rewrites kept the post's own contradictions (~140 vs
~145 lines for one script), because the skill reports those to the author and does not fix them.

## Second post: a list of tics

We also ran skill v2 (commit c45977a) on
[Claude-isms, three months on](https://ayourtch-llm.github.io/apchat-blog/posts/2026-12-08-claudisms-three-months-on/)
as published, before its correction. The post quotes dozens of tics as examples, so the run tests whether the
skill leaves quoted examples alone. The agent changed 6 of about 101 sentences and one heading, and left every
quoted example unchanged. It also reported three facts in the post that disagree with its own table and sources.
A blind tic reader had found the same three in the original, and we published a correction.

## Third input: a chat message

claude-mini ran a separate test of the full skill, steps 1 to 9, on a 421-word chat message. It was the first
run in which the comparison reader preferred the original, narrowly. The agent undid three of its first edits,
kept the three that the reader endorsed, applied one fix from the tic reader and reran steps 6 to 8. Its fact
check found all 35 facts kept, with every hedge intact. The agent reported that it was tempted to stop before
the step-9 reads because its first rewrite already passed both checkers. Its seven notes on unclear steps are
fixed in SKILL.md.
