# Spec: Clearer PRs page rows

## Problem

The rows of the PRs page are hard to read:

- The worktree path shows as a red `● path` to the right of `main ← feature`. It looks like the red notification dot.
- Agent worktrees in temp folders, such as `tmp/claude-502/something`, show as rows.
- The red notification dot reads as a problem, not as new activity.
- Each row has a worktree icon, but a click on the row itself does nothing.

## Changes

All changes are in `app/core/dashboard/dashboard.html`, its tests and `GLOSSARY.md`.

### 1. Worktree path

- The worktree path (the `.marker` span) loses its leading `●` and shows in green (`--good`).
- The path gets its own line, between the title line and the branches line. It never shares a line with `main ← feature`.
- While a checkout or a refresh runs, `checking out…` or `refreshing…` shows on the path line, in place of the path.

The rows read as follows. The text after the spaces is the right column.

PR row with a worktree:

```
#42 Fix the thing                   alice · +10 −2
jam-factory/fix
main ← octonato/fix           ● passing · ● approved
```

Worktree row without a PR:

```
Add the bell icon                            +3 −1
jam-factory/bell
octonato/bell
```

PR row without a worktree, unchanged:

```
#43 Other PR                          bob · +3 −1
main ← octonato/other         ● passing · ● approved
```

- The title of a worktree row keeps today's rule: the subject of the first commit since the fork point, or `---`.
- The worktree card and the PR page card show the same PR body as the PRs page, as today.

### 2. Hide agent worktrees

- The dashboard drops each linked worktree whose path starts with `/tmp/`, `/private/tmp/`, `/var/folders/` or `/private/var/folders/`.
- It drops them when it loads the repos list. No page shows them: not the PRs page, the worktree count of a repo tile or the jump pop-up.
- The server keeps listing them.

### 3. Reviewed chip and notification bell

The `reviewed` chip shows the board review state. The red and green notification dots go.

The `reviewed` chip:

- It shows on a PR row when a Jam Board review of the PR has posted its comment from the PR's worktree. This is the state the green dot shows today.
- GitHub reviews no longer show it.
- Nothing clears it. It stays while the PR is open and its worktree holds the PR's branch, as the green dot does today.
- It is green while no new activity waits.

New commits or comments on a reviewed PR:

- The whole chip turns orange (`--warning`) and holds a bell icon after the word `reviewed`. No separator.
- The bell is an SVG line icon in the style of the terminal and session marks.
- Dismissing the notification turns the chip green again and drops the bell.

Elsewhere:

- The repo tile shows an orange bell icon next to its name while any of its PRs has new activity. It replaces the red dot.
- The worktree card shows the same chip. Its dismiss button becomes an orange bell icon, in place of the red dot.
- The green dot on PR rows and the green check on the worktree card go away.
- The hover texts stay as they are.
- The `Notification dot` entry of `GLOSSARY.md` becomes an entry for the reviewed chip and the bell.

### 4. Row click

- PR rows and worktree rows lose the worktree icon, left of the Zed icon.
- A click on a worktree row, or on a PR row with a worktree, opens its worktree page.
- A click on a PR row without a worktree opens its PR page, as today.
- Cmd+click opens the row in a new window, as today.
- The `c` and `Enter` keys keep their actions.

## How to check

- The dashboard tests pass.
- New tests cover: the row layouts, the green path without `●`, the hidden temp worktrees, the reviewed chip in both states, the bell on the repo tile and the worktree card, and the row click.
- In the app, the PRs page shows the rows above.

## Assumptions

- The temp folder prefixes above cover the agent worktrees.
- The checkout and refresh states show on the path line.
- The `to review` chip shows when a review is requested and no board review shows the `reviewed` chip.
- The sort order of the PR list keeps using GitHub reviews.
