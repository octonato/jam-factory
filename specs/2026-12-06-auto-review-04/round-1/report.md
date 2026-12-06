# Verify: 3678e3d..df7dcf9

- target: 3678e3d..df7dcf9
- repo: /Users/renato/Sources/octonato/jam-factory/auto-review
- branch: octonato/auto-review
- head: df7dcf9
- pr: none
- run: factory:octonato/jam-factory/auto-review/session-20261206-2124-3678e3d/round-1/

## Reviewers

- jam:independent-reviewer: 397 changed lines
- superpowers:requesting-code-review: 397 changed lines

## Findings

### F1: A resumed Submit skips the duplicate filter and the follow-up questions
- severity: **should-fix**
- location: claude-plugin/skills/review/submit.md:7
- source: **jam:independent-reviewer, superpowers:requesting-code-review**

An existing `submit.md` in the run directory now makes Submit skip steps 1 to 4. At base it skipped only steps 1 and 2, and re-ran the duplicate filter of step 3. Step 2 writes that file before steps 3 and 4 run, so a resume after any stop between them skips both steps and gives no sign.

**Evidence:** A failing scenario, traced through the skill text:

1. Round 1 is posted with a should-fix finding A. The PR author neither addresses nor answers A.
2. The author pushes. Round 2's report has findings G1 and G2. A coworker's PR comment already reports G2.
3. Step 2 writes `round-2/submit.md` with G1 and G2.
4. Step 3 runs claude-plugin/skills/review/fetch-comments.sh, which fails on expired `gh` auth. submit.md:63 says "If it fails, show me the error and stop". claude-plugin/skills/review/SKILL.md:165 then sets `stage: blocked` with `blocked.stage: submit`.
5. The user fixes `gh` and runs `/jam:review`. **Blocked** (SKILL.md:192) goes back to Submit. submit.md:7 finds the file and skips steps 1 to 4.
6. The round reaches `done`. Its comment still holds G2 and has no question about A. Nothing tells the user that steps 3 and 4 never ran.
7. Once round 2 is posted, round 3 reads round 2 as the last posted round. A is not in round 2's body, so no round ever asks about it.

The same happens after an interruption during step 3 or 4, or when `gh pr view --json author` fails in step 4. The repository has no tests over the skill files, so no mutation check applies.

**Suggested fix:** On an existing file, resume at step 3. Step 3 is already safe to re-run, because it adds the `(duplicates removed)` marker only once. Make step 4 skip an open finding that already has a question block in the file. Apply the change to codex-plugin/skills/review/submit.md:7, gemini-plugin/skills/review/submit.md:7 and antigravity-plugin/skills/review/submit.md:7 too.

### F2: The Follow-up question entry sits in the Jam Board section
- severity: **nit**
- location: GLOSSARY.md:66
- source: **jam:independent-reviewer**

GLOSSARY.md:66 puts **Follow-up question** under **Jam Board**. The `review` skill writes these questions, and Jam Board only posts them. AGENTS.md says "Put it in the section that fits its area", and the **Workflow** section defines the **Review** session type.

**Suggested fix:** Move the entry to the **Workflow** section.

### F5: `--full` is silently dropped on an unfinished round
- severity: **nit**
- location: claude-plugin/skills/review/SKILL.md:113
- source: **superpowers:requesting-code-review**

The **Routing** stop for an unfinished round covers a commit hash but not `--full`. So `/jam:review --full` at stage `submit`, or at `verify` with a report written, finishes the old round with its old scope. It does not say that it ignored `--full`.

**Suggested fix:** Add `--full` to the stop at SKILL.md:113, as for a commit hash. Apply it to all four plugins.

### F6: The Answered check can match a reply about another problem
- severity: **nit**
- location: claude-plugin/skills/review/submit.md:98
- source: **superpowers:requesting-code-review**

The **Answered** check accepts "its file and line" as a match, and it treats an unsure case as answered. So the author's inline comment on the same line about another problem can mark the finding answered, and the finding never gets a question. Step 3 guards this case at submit.md:71 ("A comment on the same line about a different problem is not a match"), but step 4 does not.

**Suggested fix:** Add step 3's guard to the **Answered** check: a reply on the same line about a different problem is not an answer. Apply it to all four plugins.

### F7: The question text says "This is unchanged" when the code may have changed
- severity: **nit**
- location: claude-plugin/skills/review/submit.md:111
- source: **jam:independent-reviewer, superpowers:requesting-code-review**

Every question block says "This is unchanged and has no reply." The **Addressed** check at submit.md:97 tests whether the problem still exists, not whether the code changed. After a partial fix, the comment tells the author their code is unchanged when they did change it.

**Suggested fix:** Use text that holds in both cases, such as "This still applies at HEAD and has no reply." Apply it to all four plugins.

### F8: Commit 2e57782 describes changes it does not make
- severity: **nit**
- location: commit 2e57782 (message)
- source: **jam:independent-reviewer**

The message of 2e57782 claims the new `submit.md` step, `--full`, the four plugins, README.md and GLOSSARY.md. The commit changes only the four `fetch-comments.sh` files. If the branch merges without a squash, `git log` and `git blame` mislead, and a revert of 2e57782 does not undo what its message says.

**Suggested fix:** Squash the four commits, or reword 2e57782 to describe the `fetch-comments.sh` change only.

## Dropped

- F3: Two README stage lines are stale: fails rule 4: README.md:471 and README.md:472 stay true. They leave out the questions, but README.md:484 in the same section describes them. No reader gets a wrong result.
- F4: `/jam:review --fix --full` on a branch with no session ignores `--full`: fails rule 4: **No session** step 5 (SKILL.md:94) jumps past the `--full` check in **Session round** step 1. The new vibe session's first round reviews the whole branch anyway, so the run does what `--full` asks. See Q4.

## Open questions

- Q1: A follow-up round needs a new commit. SKILL.md:152 stops with "nothing new to review" when the range since the last round is empty. If the author only replies, `--full` is the only way to ask follow-up questions, and it re-runs every reviewer over the whole PR. Is that the intended path?
- Q2: Step 3 now runs `fetch-comments.sh` on every round, including round 1 with no findings and no posted round. Step 4 has nothing to check there. A `gh` failure now blocks a round that used to finish with "no findings". Is that cost accepted?
- Q3: The question block cites "the location, as posted" (submit.md:109). After the author moves code, that line may point at other code at HEAD, even though the **Addressed** check followed the move. Should the question cite the location at HEAD?
- Q4 (F4): Should `/jam:review --fix --full` on a branch with no session stop, as **Session round** step 1 does for a live build or vibe session?
- Q5 (F5): On an unfinished round, should `--full` stop as a commit hash does, or carry over to the next round?
- Q6 (F6): When step 4 is unsure whether a reply answers a finding, it treats the finding as answered. A finding is asked about only once, so this drops it for good. Is that the intended bias?
