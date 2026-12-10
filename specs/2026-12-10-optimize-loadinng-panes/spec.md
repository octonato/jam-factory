# Spec: load the Jam Board TUI at once, and merge its worktree panes

## Problem

`jam-board-tui` takes too long to show the board.

The poll thread sends its first board only after the whole first cycle ends (`app/tui/src/poll.rs`, `Poller::cycle`). That cycle runs, one repo after another:

- `gh pr list` through `GET /api/prs`, when the server's PR cache of the repo is empty.
- `GET /api/worktrees/stats` for the repo: several git commands per linked worktree, including the squash-merge check.
- `gh api graphql` and a second `gh pr list` through `GET /api/repos/github`, when the server's GitHub cache of the repo is empty. The server's watch loop never fills that cache, so this runs on most TUI starts.
- `GET /api/notifications` and the Rex session list.

One slow call delays the whole board. The TUI can also start GitHub calls on its own, which risks the GitHub rate limit.

The server already lists the PRs of every configured repo with `gh pr list`, one repo after another, at start and then every 5 minutes (`app/core/src/server/watch.rs`, `run` and `poll_github`). It keeps them in the PR cache.

A second problem: after a successful delete, the deleted worktree stays on the board until the next full cycle ends.

## Goals

- The board shows the worktrees as soon as `GET /api/repos` answers. Every other piece fills in as it arrives.
- The TUI never starts a GitHub call on its own. Only the `r` key does.
- A deleted worktree leaves the board as soon as the delete returns.
- The Own work and Reviews panes become one Worktrees pane.

## Design

### Server

1. **GitHub data in the watch loop.** Each pass of the watch loop, right after `poll_github` lists the PRs, fetches the GitHub name and version of each repo that has a cached PR listing, with the existing `gh api graphql` query. It stores them in the GitHub cache that `GET /api/repos/github/cached` reads. It takes the PR count from the cached listing and runs no second `gh pr list`. A failed query keeps the cached name and version, as `GET /api/repos/github` does today.
2. **Stats of one worktree.** `GET /api/worktrees/stats?worktree=<linked worktree>` returns the stats of that one linked worktree, in the shape of one entry of today's `worktrees` list. It answers `404` when the path is not a linked worktree of a configured repo. `GET /api/worktrees/stats?path=<main checkout>` stays as it is.
3. `GET /api/prs` and `GET /api/repos/github` stay. Only the TUI's `r` key and the dashboard call them.

### TUI threads

The TUI runs three worker threads. Each sends its results to the UI thread as messages. The UI thread keeps the latest value of each piece and rebuilds the board after each message.

1. **Cache thread.** It runs a cycle at start, every 5 seconds, and on request. A cycle reads, in order:
   - `GET /api/repos`. The board shows as soon as this reply arrives.
   - For each repo without an error: `GET /api/prs/cached` and `GET /api/repos/github/cached`.
   - `GET /api/notifications`.
   - The Rex session labels.

   It sends each reply as its own message as it arrives. It never calls a route that runs `gh`. A failed call keeps the last value of that piece and reports the error in the footer, as today. A successful cycle clears the error.
2. **Stats thread.** It reads the stats of each linked worktree with one `GET /api/worktrees/stats?worktree=` call each, and sends each reply as its own message. It runs at most four calls at a time. It reads every worktree when it first learns of it, then each worktree again 30 seconds after its last read. It learns the worktrees from the cache thread's repos replies. A refresh request makes it re-read every worktree now. A failed read keeps the last stats of that worktree and sets no error, as today.
3. **Refresh thread.** It runs only when the user presses `r`. For each repo, one after another, it calls `GET /api/prs` and `GET /api/repos/github`, which run `gh` on the server. It asks the stats thread to re-read every worktree. When it finishes, it asks the cache thread for a cycle. A failed call reports its error in the footer. A second `r` while a refresh runs does nothing.

The cache thread never waits on the stats thread or the refresh thread.

### Delete

- A successful delete action returns the deleted worktree path to the UI thread.
- The UI thread drops that worktree and its stats, and the row disappears on the next draw.
- The UI thread keeps the path in a deleted set. It hides that worktree in every later repos reply that still lists it. The path leaves the set once a repos reply no longer lists it.
- The delete still asks the cache thread for a cycle.

Checkout and new worktree keep asking the cache thread for a cycle. The new row shows once that cycle's repos reply arrives.

### Worktrees pane

- The Own work and Reviews panes become one Worktrees pane, titled `[1] worktrees`. The Repos pane becomes `[2] repos`. Keys `1` and `2` focus them. Key `3` no longer does anything.
- The Worktrees pane lists every linked worktree in its repo section, under the repo's main line, sorted by branch. Its columns stay as they are today. The author column shows the PR author, or the user when the row has no PR.
- **Action mark.** A row shows the action mark when the `notifications` list or the `own` list of `GET /api/notifications` holds its worktree and its PR number.
- **Delete.** On a row whose author is the user, the delete dialog warns when the work is unmerged, as the Own work pane does today. On any other row, it deletes with force, as the Reviews pane does today.
- The empty pane shows `No worktrees`.
- The help page and the footer keys follow the new panes.
- `GLOSSARY.md` replaces the **Own work pane** and **Reviews pane** entries with one **Worktrees pane** entry. It updates the **Repos pane** and **Main line** entries to match.

## Tests

- **Cache thread**: a cycle calls only `/api/repos`, the cached PR and GitHub routes, `/api/notifications` and Rex. It never calls `/api/prs` or `/api/repos/github`. It sends the repos message before the other messages. A failed call keeps the last value and reports the error. A successful cycle clears it.
- **Stats thread**: it sends one message per worktree. It re-reads a worktree after 30 seconds and not before. A refresh request re-reads every worktree. A failed read keeps the last stats.
- **Refresh thread**: `r` calls `/api/prs` and `/api/repos/github` for each repo, asks the stats thread to re-read and then asks the cache thread for a cycle. A failed call reports its error.
- **UI state**: messages that arrive in any order build the same board. The board shows from the repos message alone. A deleted worktree leaves the board at once, stays hidden while repos replies still list it, and the deleted set forgets it once a reply drops it.
- **Server**: `poll_github` fills the GitHub cache with the name and version, runs one `gh pr list` per repo, and keeps the cached name and version when the query fails. The per-worktree stats route returns one worktree's stats, and `404` for a path that is not a linked worktree of a configured repo.
- **Pane**: the UI and app tests cover one Worktrees pane, the action mark from both lists, and the delete dialog by author.

## Assumptions

- The cache cycle stays at 5 seconds, the same as today's poll interval.
- The stats thread runs at most four calls at a time.
- When the config has no `githubUser`, the server's loop polls only the repos with live watches, as it does today. The other repos then get no GitHub data until `r`. The TUI requires `githubUser`, so this does not affect it.
- After a server restart, rows show without PR data until the server's loop reaches their repo.
