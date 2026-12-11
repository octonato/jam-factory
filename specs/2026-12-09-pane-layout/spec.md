# Spec: one table layout for both Jam Board TUI panes

## Problem

The My work pane and the Reviews pane of `jam-board-tui` show different columns, with no headers. The CI glyph is too small to read. Rows of all repos sit in one flat list. The TUI does not show whether a worktree has a Rex session, or whether its branch is merged and safe to delete.

## Goal

Both panes show the same table, with a header row, grouped in one section per `org/repo`. The TUI reads every value from `jam-factory-server` or the local `rex` CLI. It never runs `gh`.

## Layout

Each pane draws one table. The first table row is the header. Below it, each repo with at least one row in the pane gets a section:

- A section header row: `org/repo`, in cyan bold, in the `Worktree` column without indent. Its other cells are blank.
- One row per worktree of that repo in the pane, sorted by branch.

Sections follow the config order of the repos, as rows do today. A repo with no row in the pane gets no section.

### Columns

| # | Header | Content |
|---|---|---|
| 1 | (none) | Rex mark: a green `▶` when a Rex session exists for the row, else a blank. |
| 2 | (none) | Action mark: the orange `●` as today, else a blank. |
| 3 | `Worktree` | Two spaces, then the branch. A worktree with a detached HEAD shows its short sha. |
| 4 | `PR` | `#{number}` of the open PR, else a blank. |
| 5 | `Title` | The PR title. Without an open PR: the subject of the first commit since the fork point. Without such a commit: a blank. This column fills the free width. |
| 6 | `CI` | `passing` in green, `failing` in red or `running` in yellow. A blank without an open PR or without checks. |
| 7 | `Author` | The PR author. Without an open PR: `githubUser` from the config. |
| 8 | `Status` | See **Status**. |
| 9 | `Diff` | `+{additions}` in green, a space, `−{deletions}` in red, as on the Jam Board Desktop PRs page. A PR row takes the PR's counts. A row without an open PR takes the counts from `/api/worktrees/stats`. A blank when no counts are known. |

Each column except `Title` fits its widest cell, header included. Section header rows count only toward the `Worktree` column.

### Status

The first match wins:

1. `draft`: the open PR is a draft.
2. `approved`: the PR's review state is `approved`.
3. `review requested`: the PR has an open review request (`reviewRequested`).
4. `to review`: any other open PR.
5. `merged`: no open PR, and `merged` is true in `/api/worktrees/stats`.
6. A blank otherwise.

A PR with changes requested follows the same order. It shows `review requested` or `to review`.

## Selection and keys

Only worktree rows are selectable. Section header rows and the table header are skipped by up, down and the initial selection. Every key keeps its current action on the selected worktree row.

## Data

### Server: `merged` in `/api/worktrees/stats`

Each entry of the `/api/worktrees/stats` reply gains a `merged` boolean. It is true when the HEAD or the upstream of the main checkout holds the worktree's work, as `/api/worktrees/merged` checks today, and the worktree's HEAD is not on the first-parent history of that target. The second condition keeps a fresh worktree with no commits from showing `merged`. It also hides a branch merged by fast-forward, which then shows a blank.

`/api/worktrees/merged` and `/api/worktrees/remove` keep their current behaviour.

### TUI: worktree stats

The TUI reads `/api/worktrees/stats?path={main checkout}` for each repo. It reads them on the first poll cycle, on `r`, and every 30 seconds. It keeps the last good reply of each repo when a read fails.

### TUI: Rex sessions

On each poll cycle, the TUI calls `rex api call session.list`. A row has a Rex session when a session label equals the label `t` opens for that row: `{author}@{org}/{repo}/{last branch segment}`, where the author is the PR author in the Reviews pane and `githubUser` in the My work pane. When the call fails, no row shows the Rex mark, and the footer shows no error.

### No `gh`

The TUI keeps its current server calls for PRs and marks. It adds only `/api/worktrees/stats` and `rex api call session.list`.

## Glossary

Update `GLOSSARY.md`:

- **Rex mark**: The green `▶` on a Jam Board TUI row whose worktree has a Rex session.
- **PR status**: The `Status` column of a Jam Board TUI row: `draft`, `approved`, `review requested`, `to review` or `merged`.

## How to check

- Unit tests in `app/tui` render both panes on a `TestBackend`. They check the header row, the section headers, the indented branches, each column's text and the column alignment across sections.
- Unit tests check each Status rule and its order.
- Unit tests check that selection skips section header rows.
- Unit tests check the Rex mark from a stubbed `session.list` reply, and no mark when the call fails.
- Server tests check `merged` in `/api/worktrees/stats` for: a fresh worktree (false), a squash-merged branch (true), a branch merged with a merge commit (true), and an unmerged branch (false).
- `just` build, test and format checks pass in `app/`.

## Assumptions

- The `Worktree` header stays as asked, though the cell shows the branch.
- The Rex mark comes before the action mark.
- The Rex call runs on every 5-second poll cycle. The stats call runs every 30 seconds, since it runs three `git` commands per worktree.
- A failed stats read leaves Title and Diff blank for rows without an open PR. It shows no footer error.
- The `Status` column replaces today's review column. `changes requested` and `commented` no longer show.
