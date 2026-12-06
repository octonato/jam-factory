# Deferred: session-20261206-2124-3678e3d

### E1: The Follow-up question entry sits in the Jam Board section
- round: 1 (F2)
- location: GLOSSARY.md:66
- issue: none

GLOSSARY.md:66 puts **Follow-up question** under **Jam Board**. The `review` skill writes these questions, and Jam Board only posts them. AGENTS.md says "Put it in the section that fits its area", and the **Workflow** section defines the **Review** session type.

**Suggested fix:** Move the entry to the **Workflow** section.

### E2: `--full` is silently dropped on an unfinished round
- round: 1 (F5)
- location: claude-plugin/skills/review/SKILL.md:113
- issue: none

The **Routing** stop for an unfinished round covers a commit hash but not `--full`. So `/jam:review --full` at stage `submit`, or at `verify` with a report written, finishes the old round with its old scope. It does not say that it ignored `--full`.

**Suggested fix:** Add `--full` to the stop at SKILL.md:113, as for a commit hash. Apply it to all four plugins.

### E3: The Answered check can match a reply about another problem
- round: 1 (F6)
- location: claude-plugin/skills/review/submit.md:98
- issue: none

The **Answered** check accepts "its file and line" as a match, and it treats an unsure case as answered. So the author's inline comment on the same line about another problem can mark the finding answered, and the finding never gets a question. Step 3 guards this case at submit.md:71, but step 4 does not.

**Suggested fix:** Add step 3's guard to the **Answered** check: a reply on the same line about a different problem is not an answer. Apply it to all four plugins.

### E4: The question text says "This is unchanged" when the code may have changed
- round: 1 (F7)
- location: claude-plugin/skills/review/submit.md:111
- issue: none

Every question block says "This is unchanged and has no reply." The **Addressed** check tests whether the problem still exists, not whether the code changed. After a partial fix, the comment tells the author their code is unchanged when they did change it.

**Suggested fix:** Use text that holds in both cases, such as "This still applies at HEAD and has no reply." Apply it to all four plugins.

### E5: Commit 2e57782 describes changes it does not make
- round: 1 (F8)
- location: commit 2e57782 (message)
- issue: none

The message of 2e57782 claims the new `submit.md` step, `--full`, the four plugins, README.md and GLOSSARY.md. The commit changes only the four `fetch-comments.sh` files.

**Suggested fix:** Squash the four commits, or reword 2e57782 to describe the `fetch-comments.sh` change only.

### E6: Follow-up questions need a new commit
- round: 1 (Q1)
- location: claude-plugin/skills/review/SKILL.md:152
- issue: none

SKILL.md:152 stops with "nothing new to review" when the range since the last round is empty. If the author only replies, `--full` is the only way to ask follow-up questions, and it re-runs every reviewer over the whole PR. Is that the intended path?

**Suggested fix:** none given.

### E7: Step 3 now runs `fetch-comments.sh` on every round
- round: 1 (Q2)
- location: claude-plugin/skills/review/submit.md:65
- issue: none

Step 3 now runs `fetch-comments.sh` on every round, including round 1 with no findings and no posted round. Step 4 has nothing to check there. A `gh` failure now blocks a round that used to finish with "no findings". Is that cost accepted?

**Suggested fix:** none given.

### E8: The question cites the location as posted
- round: 1 (Q3)
- location: claude-plugin/skills/review/submit.md:109
- issue: none

The question block cites "the location, as posted". After the author moves code, that line may point at other code at HEAD, even though the **Addressed** check followed the move. Should the question cite the location at HEAD?

**Suggested fix:** none given.

### E9: `--fix --full` on a branch with no session ignores `--full`
- round: 1 (Q4)
- location: claude-plugin/skills/review/SKILL.md:94
- issue: none

Should `/jam:review --fix --full` on a branch with no session stop, as **Session round** step 1 does for a live build or vibe session?

**Suggested fix:** none given.

### E10: `--full` on an unfinished round: stop or carry over
- round: 1 (Q5)
- location: claude-plugin/skills/review/SKILL.md:113
- issue: none

On an unfinished round, should `--full` stop as a commit hash does, or carry over to the next round?

**Suggested fix:** none given.

### E11: An unsure reply match drops the finding for good
- round: 1 (Q6)
- location: claude-plugin/skills/review/submit.md:98
- issue: none

When step 4 is unsure whether a reply answers a finding, it treats the finding as answered. A finding is asked about only once, so this drops it for good. Is that the intended bias?

**Suggested fix:** none given.
