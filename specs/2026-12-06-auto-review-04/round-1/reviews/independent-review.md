NEEDS WORK

## Findings

1. **should-fix**: `claude-plugin/skills/review/submit.md:7`. The same line is at `codex-plugin/skills/review/submit.md:7`, `gemini-plugin/skills/review/submit.md:7` and `antigravity-plugin/skills/review/submit.md:7`.
   A resumed Submit now skips the duplicate check and the follow-up questions. This breaks existing behaviour, and it drops the new feature without any sign.
   - Before the change, an existing `submit.md` skipped only steps 1 and 2 and still ran step 3 (`3678e3d:claude-plugin/skills/review/submit.md:7`: "Skip steps 1 and 2, and go to step 3").
   - Now it skips steps 1 to 4. Step 2 writes `submit.md` before steps 3 and 4 run. So any stop between step 2 and the end of step 4 leaves a file that a resume posts as it is.

   **Evidence (failing scenario):**
   1. Round 1 of a review session is posted. Its `round-1/submitted.md` holds finding A, and the author has not touched A.
   2. The author pushes, and you run `/jam:review`. Round 2's report has two findings. One of them repeats a problem a coworker already reported on the PR.
   3. Step 2 writes `round-2/submit.md`. Step 3's `fetch-comments.sh` fails, for example because `gh` auth expired, the network is down, or the sandbox escape is denied. The rule "If it fails, show me the error and stop" (`submit.md:63`) applies. `claude-plugin/skills/review/SKILL.md:165` then sets `stage: blocked` with `blocked.stage: submit`.
   4. You fix `gh` and run `/jam:review`. Routing goes to **Blocked**, which answers yes (`SKILL.md:192`), and then to **Submit**. `submit.md:7` sees the file and skips steps 1 to 4.
   5. The session reaches `done` and reports a normal Done.

   **Wrong result:**
   - The comment still holds the finding the coworker already reported.
   - It has no question about A.
   - Nothing tells you that steps 3 and 4 never ran.

2. **nit**: `submit.md:111`. The fixed question text says "This is unchanged". The **Addressed** check (`submit.md:97`) tests whether the problem still exists, not whether the code changed. Say the author rewrote the code but kept the problem. The comment then tells them something false about their own change.

3. **nit**: `SKILL.md:94`. **No session** step 5 jumps to **Session round** step 6, past the new `--full` check in step 1. So on a branch with a PR but no live session or review, `/jam:review --fix --full` starts a vibe session and ignores `--full`. `README.md:491` says `--full` "works only on review sessions". The effect is small, because the first vibe round reviews the whole branch anyway.

4. **nit**: `GLOSSARY.md:66`. **Follow-up question** sits in the **Jam Board** section. The `review` skill writes these questions, and Jam Board only posts them. The **Review** session type is defined under **Workflow**. `AGENTS.md` says: "Put it in the section that fits its area."

5. **nit**: Commit `2e57782`. Its message claims the new `submit.md` step, `--full`, the four plugins, `README.md` and `GLOSSARY.md`. The commit only changes the four `fetch-comments.sh` files. The history misleads unless the commits are squashed.

## Questions

- A follow-up round needs a new commit. `SKILL.md:152` stops with "nothing new to review" when the range since the last round is empty. If the author only replies or pushes nothing, the only way to ask follow-ups is `--full`, which re-runs every reviewer over the whole PR. Is that the intended path?
- Step 3 now runs `fetch-comments.sh` on every round. That includes round 1 with no findings and no posted round, where step 4 has nothing to check. A `gh` failure there now blocks a round that used to finish with "no findings". Is that cost accepted?
- The question block cites "the location, as posted". After the author moves code, that line may point at different code at HEAD, even though the **Addressed** check followed the move.

## Verification

- **Target:** commit range `3678e3d..df7dcf9`, head `df7dcf9`. That is 4 commits and 15 files, all part of the task.
- **Read:**
  - The full diff, plus the head versions of `claude-plugin/skills/review/SKILL.md`, `submit.md`, `fetch-comments.sh` and `claude-plugin/skills/take/state.md`.
  - `app/core/src/server/submit.rs`, to check the `submitted.md` format and that `posted` is gh's `submitted_at` in ISO-8601 UTC. `review_body` strips the `(duplicates removed)` marker and posts a question-only `submit.md`.
  - `app/core/dashboard/dashboard.html` does not parse the findings in `submit.md`. `delete_file` exists in `app/mcp/src/tools.rs`.
- **Cross-plugin parity:** a script compared each plugin's text against the claude plugin, at base and at head. The plugins differ only in their existing platform wording: plugin or extension root, `$jam:` prefix, sandbox flag, `AGENTS.md`, `argument-hint`. The four `fetch-comments.sh` files are the same blob, `c9f69ff`.
- **Script check:** I ran the head `fetch-comments.sh` on a temporary copy, with a stub `gh` that applies each `--jq` filter to fixture JSON.
  - Every header line ends with an ISO-8601 time.
  - Our own posted review shows exactly at its `posted` time, so the strict "created after" rule leaves it out.
  - A review with an empty body is dropped.
- **Mutation check:** not run. `git worktree add` failed in the sandbox with "Operation not permitted" on `.git/worktrees`. The retry outside the sandbox was denied by the auto-mode classifier, so no worktree was created. The repository has no tests over the skill files either. Only `app/` has tests, and this diff does not touch `app/`, so a mutation would have no test to fail. Finding 1 relies on a failing scenario instead.
- **App tests:** not run, because `app/` is unchanged.
