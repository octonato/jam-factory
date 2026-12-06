## Review: 3678e3d..df7dcf9 (follow-up questions and `--full`)

I reviewed the whole diff in one pass. To check the board's side, I also read `app/core/src/server/submit.rs` (how `submitted.md` is written and which rounds can be posted), the dashboard's `postableRound` and `roundClosed`, and `claude-plugin/skills/take/state.md`.

### Strengths

- **Plugin parity is exact.** I diffed each plugin against `claude-plugin` at base and at head. The only new differences are the existing platform wording: `${CLAUDE_PLUGIN_ROOT}` versus "plugin root" or "extension root", and `/jam:` versus `$jam:`. `gemini-plugin/commands/review.toml` and all four descriptions match.
- **Asking only once works.** Step 4 reads only the last posted round and skips its `**[question]**` blocks. The board posts only the latest round (`submit.rs`, "is not the latest round"), so an unposted round can never be posted later. I traced posted and unposted rounds, rounds with nothing to post, and rebase or `--full` re-finds. In each case a finding is asked about at most once.
- **The time comparison is sound.** `posted` is GitHub's `submitted_at` from the post reply, and `fetch-comments.sh` now prints GitHub's `created_at` and `submitted_at`. Both times come from the same clock, in ISO-8601 UTC. I checked the new `jq` filters on sample data.
- **The nothing-to-post path is handled cleanly.** Step 4 deletes a `submit.md` left holding only `(duplicates removed)`. The `comment` run line still closes the round.
- **The `--full` checks are complete.** It conflicts with a commit hash. Build and vibe sessions reject it. It changes nothing on round 0. The step renumbering in **Session round** and the "step 6" reference in **No session** are consistent in all four plugins.

### Issues

#### Critical (Must Fix)
None.

#### Important (Should Fix)

1. **A resumed Submit skips both the duplicate filter and the follow-up questions.** See `claude-plugin/skills/review/submit.md:7`, and the same line in the other three plugins.
   - At base, an existing `submit.md` skipped steps 1–2 and re-ran step 3, the duplicate filter. Re-running it is safe, since the marker is added "only once". Now an existing file skips steps 1–4.
   - Failing scenario:
     1. Round 1 is posted with a should-fix F.
     2. Round 2's step 2 writes `submit.md` with new findings G1 and G2. A coworker's comment already reports G2.
     3. Step 3's `fetch-comments.sh` fails, for example on a `gh` network or auth error ("If it fails, show me the error and stop", line 63).
     4. `SKILL.md:165` sets `blocked.stage: submit`. The user fixes the cause, and **Blocked** (`SKILL.md:192`) goes back to Submit.
     5. `submit.md` exists, so steps 1–4 are skipped. The round ends `done` with G2 still in it and no question about F.
   - Two requirements break on this path: new findings already on the PR are dropped, and open findings get a question. This was handled at base.
   - F is also lost for good. Round 3 reads round 2 as the last posted round, and F is not in round 2's body.
   - The same happens after an interruption or a `gh pr view --json author` failure during step 4.
   - Fix: on an existing file, resume at step 3. Make step 4 skip any open finding that already has a question block in the file.

#### Minor (Nice to Have)

2. **`--full` is silently ignored when the round resumes.** See `SKILL.md:113`.
   - The **Routing** check that stops a commit hash on an unfinished round does not cover `--full`.
   - Failing scenario: `/jam:review --full` while the live review is at `submit`, `blocked`, or `verify` with a report written. The run finishes the old round, with its old scope, and drops the flag. It says nothing about `--full`.
   - The commit hash, the sibling scope argument, stops with a message in this case.

3. **The "Answered" rule can match an unrelated reply.** See `submit.md:98`.
   - It lists "its file and line" as enough for a match, and unsure cases count as answered.
   - Step 3 guards against this explicitly at line 71: "A comment on the same line about a different problem is not a match." Step 4 has no such guard.
   - Failing scenario: the author leaves an inline comment on the same line, replying to another reviewer about something else. F is then treated as answered, and no question is asked.

4. **The question text can be false.** See `submit.md:111`.
   - "This is unchanged" is wrong when the author changed the code but the problem remains. A partial fix is the typical case.
   - The author is then told the code is unchanged when they did change it.

5. **Two README lines are stale.** See `README.md:471` and `README.md:472`.
   - **submit** still says it only "drops the findings already on the PR".
   - **done** still says "its number of findings". The skill now also shows the number of questions.

### Declined to judge

- `--full --fix` on a branch with no session starts a vibe session and ignores `--full`. That vibe round reviews the whole branch anyway, so nothing goes wrong.
- Follow-up questions need new commits, because Verify step 4 stops on an empty diff. The spec makes a push the trigger, and `--full` covers the other case.
- Nits get questions too, with no cap. The spec says "each of those findings".
- A question block has no link to the original review or problem text. That is a design choice the spec leaves open.
- For bot PR authors, `gh pr view` gives `app/x` while the REST API gives `x[bot]`. Bots do not answer findings.
- "Posted round" is not in `GLOSSARY.md`. The **Submit** entry makes it clear enough, so there is no concrete failure.
- The **Follow-up question** entry sits in the Jam Board section rather than Workflow (`AGENTS.md`: "the section that fits its area"). There is no concrete failure.
- The review skill's description is now 1023 characters, one under the 1024-character limit of Agent Skills and Codex. Nothing fails today, but the next sentence added will break it.
- Edited replies (`updated_at`) are ignored, and HEAD can move between a blocked Submit and its resume. Both are edge cases or predate this change.
- **Done** tells the user to Submit even when the round has nothing to post. This predates the change.

### Recommendations

- Fix issue 1 first. Every follow-up question depends on Submit running steps 3 and 4.
- Plan for the description limit before the next change to this skill.

### Assessment

**Ready to merge?** With fixes

**Reasoning:** The feature meets the spec on the normal path, and all four plugins match. But a blocked or interrupted Submit now skips the duplicate filter and the follow-up questions. This drops an open finding for good and regresses behaviour that worked at base.
