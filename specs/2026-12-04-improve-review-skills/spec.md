# Spec: `/jam:review` defaults to a review session on a branch with no live session

## Problem

Commit de5614e changed `/jam:review` with no PR argument. On a branch with no live session, it now starts a vibe session from the branch (**No session** in `skills/review/SKILL.md`, then **Start from the branch** in `skills/take/vibe.md`). A vibe session's round stops before triage. It never reaches **Submit**. So the reviewer gets no `submit.md` and no check against the comments already on the PR.

A branch with no live session is almost always a coworker's PR that I checked out to review. I run `/jam:review` there to write the PR comment, not to fix the code for the author.

## Change

`/jam:review` routes by the branch's sessions:

| Branch state | `/jam:review` | `/jam:review --fix` |
|---|---|---|
| A live build or vibe session | adds a verify round to it (unchanged) | adds a round, then triages and fixes (unchanged) |
| No live session, a live review | resumes the review (unchanged) | resumes the review with `--fix` (unchanged) |
| No live session, no live review | starts a review session for the branch's open PR, ending at **Submit** | starts a vibe session from the branch, adds a round, then triages and fixes |

A PR number or URL keeps its behaviour: it reviews that PR as a review session, and stops when the branch has a live build or vibe session.

### `skills/review/SKILL.md`

- **No session** step 1 sends the run to **Checks** when I passed a PR number or URL, or when I did not pass `--fix`. Steps 2 to 5 run only with `--fix`.
- **Checks** step 2: when the branch has no PR, tell me the branch has no live session and no PR. Tell me to open a PR, or to run `/jam:review --fix` to review and fix the branch in a vibe session. Stop.
- The frontmatter `description` says: with no live session, it reviews the branch's open PR as a review session; with `--fix` and no live session, it starts a vibe session for the round instead.

### Other files

- `skills/take/vibe.md`, **Start from the branch**: `/jam:feedback` and `/jam:review --fix` route here.
- `gemini-plugin/commands/review.toml`: the same `description` as the skill.
- `README.md`: **Review sessions**, the **Vibe sessions** paragraph that names `/jam:review`, the skills table and the review table follow the new routing. `/jam:review` with no argument starts a review session for the current branch's PR, or runs its next round.
- `GLOSSARY.md`: **Vibe** names `/jam:review --fix`, not `/jam:review`. **Review** says `/jam:review` reviews a coworker's PR on a branch with no live session, or the PR you name.

Apply each change to all four plugins: `claude-plugin`, `codex-plugin`, `gemini-plugin` and `antigravity-plugin`. Keep each plugin's own command syntax, such as `$jam:review` in Codex.

## How to check

- Read **No session** and **Checks** of each plugin's `skills/review/SKILL.md`. Walk the four rows of the table above, with and without `--fix`. Each lands where the table says.
- `grep` the four plugins, `README.md` and `GLOSSARY.md` for text that still says `/jam:review` with no argument starts a vibe session. None is left.
- Each plugin's copy of a changed file differs from the Claude copy only in the plugin-specific syntax it already had.

## Assumptions

- With no live session, no `--fix` and no open PR, `/jam:review` stops and tells me to open a PR or pass `--fix`. A review session needs a PR: **Submit** drops the findings already on it.
- With `--fix` and a live review, `/jam:review --fix` resumes the review, as it does today. It does not start a vibe session.
- A vibe session started from the branch counts as a live session. Once `/jam:review --fix` or `/jam:feedback` starts one, a later `/jam:review` adds a round to it.
- Jam Board needs no change. It already draws review sessions and vibe sessions with `origin: branch`.
