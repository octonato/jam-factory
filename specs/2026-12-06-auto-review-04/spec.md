# Spec: follow-up review round

## Problem

A review session posts its findings on a coworker's PR. The author then pushes changes, and I run `/jam:review` again. Today the next round reviews only the new commits. Step 3 of `submit.md` drops every new finding that our earlier review already reports. Nothing tells the author that a finding we posted is still unaddressed and unanswered.

A later round should check the findings of the last posted round. It asks the author about each finding that is neither addressed nor answered. It says nothing about the rest. A new `--full` flag lets a later round review the whole PR again, to catch issues missed before.

## Terms

- **Posted round**: a round of the session whose `round-N/submitted.md` exists. Jam Board writes that file when it posts the round's comment.
- **Our findings**: the findings in the body of a posted round's `submitted.md`. Questions in that body are not findings.
- **Reply**: a PR comment, an inline review comment or a review body by the PR author, created after the posted round's `posted` time.

## Change

### 1. `--full` (`skills/review/SKILL.md`)

- **Arguments** gains the flag `--full`: a later round of a review session reviews the whole PR.
- If I pass `--full` with a commit hash, tell me they conflict and stop. Check this before any file or mode changes.
- **Session round**: if I pass `--full`, tell me that `--full` applies only to review sessions and stop. Check this before step 2.
- **Verify** step 3, the case **No commit hash, and `round` is above `0`**: with `--full`, the scope is the whole PR. Tell me in one line that `--full` asked for it. Without `--full`, the scope stays as today.
- `--full` on round 0 changes nothing: the first round already reviews the whole PR.
- The `description`, the `argument-hint` and the `allowed-tools` stay as they are, apart from naming `--full` in the description and the hint.

### 2. Follow-up check (`skills/review/submit.md`)

A new step runs after step 3, **Drop the findings already on the PR**, and before the final count. Its title is **Ask about our open findings**.

1. Find the latest posted round before the current round. List the session's files and take the highest `K` below the current round with `round-K/submitted.md`. If there is none, skip this step.
2. Read `round-K/submitted.md`. Take our findings from its body: each `**[must-fix]**`, `**[should-fix]**` or `**[nit]**` block with its title, location and problem. Skip each `**[question]**` block. A finding is asked about only once.
3. Take the PR author's login from `gh pr view {pr} --json author`.
4. For each finding:
   - **Addressed**: read the code at HEAD where the finding points, and wherever the code moved. If the problem no longer exists, skip the finding.
   - **Answered**: if a reply from the comments step 3 fetched covers the finding, skip it. Match on content: a quote of the finding, its file and line, or its problem. Don't match on wording alone. When you are unsure, treat the finding as answered and tell me about the doubt.
   - **Open**: otherwise, the finding gets a question.
5. Add one question block per open finding to `{run directory}/submit.md`, before the first finding. Create the file when it does not exist. Keep the `(duplicates removed)` line first when it is there.
6. List the open findings for me, each with its title. List the answered findings with the link of the reply.

The question block:

```markdown
**[question]**
<the finding's short title, as posted>

`<the location, as posted>`

This is unchanged and has no reply. Was it an oversight, or a deliberate choice?
```

Separate blocks with a blank line, as for findings.

### 3. Other changes to `submit.md`

- The intro says the procedure turns `report.md` and the last posted round into a comment.
- Step 2 allows `**[question]**` blocks, written by the new step only. Step 1 and step 2 write no question.
- Step 2, "If step 1 picks no finding, write no file. Tell me there are no findings and stop." becomes: write no file, then go to step 3. Step 3 skips its fetch-based removal when no file exists, but still runs the fetch for the new step.
- Step 3, "If no finding is left, tell me the PR comments already cover every finding and stop." becomes: delete nothing, and go on to the new step. When `submit.md` holds no finding and no question after the new step, delete the file with `delete_file` and tell me the round has nothing to post.
- The last line gives the path, the number of questions and the number of findings left.
- On a resume with an existing `submit.md`, the procedure skips steps 1 to 3 and the new step, and uses the file as it is.
- Step 3 still drops a new finding that any PR comment reports, our posted reviews included. A finding we asked about, one the author answered and one the author addressed are never raised again as new.

### 4. `fetch-comments.sh`

Each header line also prints the comment's time: `created_at` for issue and inline comments, `submitted_at` for reviews. For example: `## comment by alice at 2026-12-05T18:02:11Z`. The rest of the output stays the same.

### 5. `skills/review/SKILL.md`, **Submit** and **Done**

- **Submit** step 2: the session goes to `done` when `submit.md` holds no question and no finding.
- **Done**: shows the number of questions and the number of findings in `submit.md`, or that the round has nothing to post.

### 6. All plugins

Make the same changes in the review skill of `claude-plugin`, `codex-plugin`, `gemini-plugin` and `antigravity-plugin`. Keep each copy's platform wording, such as the plugin root, the sandbox flag and the tool names. `gemini-plugin/commands/review.toml` gets the same description as the gemini `SKILL.md`.

### 7. Docs

- `README.md`, **Review sessions**: a later round asks about our findings of the last posted round that the author neither addressed nor answered, once. `--full` reviews the whole PR. The calls table gains `/jam:review --full`. The command tables name `--full`.
- `GLOSSARY.md`, next to **Submit**: **Follow-up question**: A question in a review round's comment about a finding of the last posted round that the PR author neither addressed nor answered. The factory asks it once.

## Out of scope

- Build and vibe sessions. They post nothing to GitHub.
- Review rounds with `--fix`. They triage instead of posting.
- Jam Board. It posts `submit.md` as it stands.
- Telling the author which findings they addressed or declined.

## How to check

The change is skill prose and one shell script. There are no automated tests for skills.

- `bash -n` passes on each `fetch-comments.sh`.
- Running `fetch-comments.sh` on a PR with comments prints the time on each header line.
- The four copies of `SKILL.md`, `submit.md` and `fetch-comments.sh` differ only in platform wording: compare them with `diff -r`.
- Read the new step against these cases:
  - No posted round before the current round: no question, as today.
  - A posted round's finding fixed at HEAD: no question.
  - A finding with a reply from the PR author after `posted`: no question.
  - A finding unchanged and unanswered: one question block, before the findings.
  - A finding asked about in round 2 and still open in round 3: no question in round 3.
  - Round 2 ran but was never posted: round 3 follows up round 1's findings.
  - No new finding and one question: `submit.md` holds only the question.
  - No new finding and no question: no `submit.md`, and the session reaches `done`.
- `just test` in `app/` still passes. Submit on the board posts a `submit.md` that starts with a question block.

## Assumptions

- Only the PR author's comments count as replies. A comment by someone else does not answer a finding.
- A question block uses the location the finding had when we posted it.
- Only the last posted round needs a check. Each earlier posted finding was already followed up by a later posted round.
- An unsure match on a reply counts as answered: a wrong question costs more than a missed one.
- The new step runs in the main conversation. It adds no agent, no stage and no `runs.jsonl` stop. Its work is part of the `comment` line.
- `--full` with no new commits still runs: I asked for it.
- The flag name is `--full`.
