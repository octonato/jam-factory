# Spec: notify new commits on a reviewed PR

## Problem

After the user posts a review, the PR's author pushes fixes. Today the user learns about it only by checking GitHub. Jam Board should watch each PR the user reviews and show a red dot when the author has pushed. The dot never interrupts. The user refreshes the branch, checks the change, and then starts another round or approves the PR. The user may also dismiss the dot without acting.

## Change

### Watches

A new module, `app/core/src/server/watch.rs`, owns the watches. `Server::start` starts one background thread for it. The thread runs `git` and `gh` through `prs::Runner`, so tests can stub them.

The server stores the watches in `~/.jam-factory/watches.json`. Each watch holds:

- `repo`: the path of the main checkout.
- `number`: the PR number. `repo` and `number` together are the watch's key.
- `worktree`: the path of the linked worktree.
- `head`: the full sha of the PR's GitHub head at the last poll, or null before the first poll.
- `dismissed`: the full sha of the head the user dismissed, or null.

A missing file means no watches. Each write replaces the whole file.

#### Every 5 seconds

The thread:

1. Lists the sessions through the store. Each live session with `flow: review`, a `pr` and a `worktree` gets a watch when it has none. The `worktree` must be a linked worktree of a configured main checkout (`worktrees::linked_worktree`). Archived sessions and build or vibe sessions register nothing.
2. Drops each watch whose worktree folder no longer exists.
3. Reads `git rev-parse HEAD` in each watched worktree and keeps it in memory. A failed call keeps the last value.

A new watch starts with `head: null` and `dismissed: null`. The next GitHub poll, below, runs at once for its main checkout.

#### Every 5 minutes

At start, every 5 minutes, and after a new watch, the thread runs `list_prs` once per main checkout that has a watch. The call also refreshes the PR cache. `LIST_FIELDS` in `prs.rs` gains `headRefOid`.

- For each watched PR in the list, it stores `headRefOid` as `head`.
- For each watched PR missing from a successful list, it runs `gh pr view {number} --json state` in the main checkout. When `state` is `MERGED` or `CLOSED`, the watch ends.
- A failed `gh` call changes no watch.

#### The notification

A watch notifies when all of these hold:

- `head` is not null.
- `head` differs from the worktree's HEAD.
- `head` differs from `dismissed`.

A branch refresh that brings the worktree to `head` clears the notification. A later push gives a new `head`, which notifies again.

#### Routes

- `GET /api/notifications` replies `{ "notifications": [{ "repo", "number", "worktree", "head" }] }`, one entry per notifying watch.
- `POST /api/notifications/dismiss?path={worktree}` sets the worktree's watch's `dismissed` to its `head`. It replies 204.
  - A request from another origin gets 403 (`same_origin`).
  - A missing path, or a path with no watch, gets 404.
- After a successful `POST /api/worktrees/refresh`, the server sets the thread's in-memory HEAD of that worktree to the new head. The dot clears without waiting for the next 5-second tick.

### The board

`poll` also loads `/api/notifications` every 2 seconds. A failed load keeps the last list.

#### Repo tile

While any watch of the main checkout notifies, the repo tile shows a red dot next to the repo's name. Its title is `New commits on 1 PR you review`, or `New commits on {n} PRs you review`.

#### PRs page

The row of a notifying PR shows the red dot next to its terminal and session marks. Its title is `New commits since your review`. A click or Enter on the row opens the worktree page, as today.

#### Worktree card

While the worktree's watch notifies, the card's PR row (`worktreePrHtml`) shows a red-dot button first among its actions. Its title is `New commits on PR #{n}. Dismiss (x)`.

A click posts the dismiss. The button leaves once the reply comes. On an error reply, the board shows `Could not dismiss: {reply text}` in the modal (`tell`).

#### The `x` key

`x` on the worktree page does what the button does. This covers the Terminal item, the GitHub item and each session item. `x` does nothing when the worktree has no notification.

A standalone worktree window shows the card, so it has the button and `x`. Jam Board adds no header dot and no Go menu item.

#### Help

The shortcuts help lists `x`, "Dismiss the new-commits notification", in the **Worktree page** and **Session item** sections.

### Docs

- `README.md`: a paragraph on watches. It says when a watch starts and ends, where the red dot shows, and that `u` or `x` clears it.
- `GLOSSARY.md`, **Jam Board** section, after **Branch refresh**:
  - **Watch**: The server's record of a PR with a live review session. It ends when the PR is merged or closed, or its worktree is removed.
  - **Notification dot** (red dot): The mark on a repo tile, a PR row and a worktree card. It shows that a watched PR's head moved past its worktree's HEAD.

## How to check

- `just test` and `just check` in `app/` pass.
- Rust tests in `watch.rs`, with a stub runner, a fake store and a temp home:
  - A live review session with a `pr` registers a watch. A build session, a vibe session, an archived session and a session whose worktree is not a linked worktree register none.
  - A watch whose worktree folder is gone is dropped.
  - A watched PR missing from the list ends when `gh pr view` gives `MERGED` or `CLOSED`, and stays when it gives `OPEN`.
  - A failed `gh pr list` or `gh pr view` changes no watch.
  - The notify rule: a null head, a head equal to the worktree's HEAD and a head equal to `dismissed` do not notify. Any other head does.
  - Watches written to `watches.json` load again after a restart.
- Rust tests of the routes:
  - `GET /api/notifications` lists only notifying watches.
  - A dismiss from a foreign origin is 403. A missing path or a worktree without a watch is 404. A dismiss replies 204 and the watch stops notifying.
  - A successful refresh clears the worktree's notification.
- Dashboard tests:
  - A notifying watch shows the dot on its repo tile, its PR row and its worktree card. Without one, none shows.
  - The tile title counts the notifying PRs.
  - A click on the card's dot button and `x` on the worktree page and on a session item send `POST /api/notifications/dismiss?path=…`.
  - `x` without a notification sends nothing.
  - An error reply shows `Could not dismiss: {text}`.
  - The shortcuts dialog lists `x` in both sections.

## Assumptions

- Only review sessions register watches. Rounds that `/jam:review` adds to build or vibe sessions do not.
- "Launching a review" means any live review session, whether `r`, the Review button or a hand-typed `/jam:review` started it.
- Archiving the review session does not end its watch. Jam Board has no switch to stop a watch.
- A worktree that is already behind the PR head when its watch starts shows the dot at the first poll.
- The 5-minute poll is the server's own. The board's repo refresh keeps its own timer.
- Each watched worktree holds one PR, so the dismiss route takes the worktree path.
- The review ready and review blocked events, the notifications page, its checkboxes, its keys and the ⌘R binding are out of scope.
