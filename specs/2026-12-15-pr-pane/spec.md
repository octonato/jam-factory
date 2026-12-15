# Spec: PRs pane and new PR marks in the Jam Board TUI

## Goal

Show the open PRs of a repo in a third pane of the Jam Board TUI, in place of the PRs modal. Mark repos that received new PRs, so I see new PRs to review without opening each repo.

The server polls GitHub for new PRs on a per-repo interval, spread over time. The TUI never calls GitHub for this. It reads the result from the local server.

## Today

- The TUI has two panes: `[1]-Worktrees` on top and `[2]-Repos` below, sized to its repo count (app/tui/src/ui.rs:169).
- Enter on a main line, in either pane, opens the PRs modal from the cached PR list (`main_action`, app/tui/src/app.rs:598). The modal filters with `/`, checks out with `c`, reviews with `r` and opens with `o`.
- The server lists PRs with `gh pr list` only on an explicit request: `GET /api/prs?path=` (Cmd-r in the TUI) or `GET /api/repos/github?path=`. The watch thread (app/core/src/server/watch.rs:741) only counts the cached list. Nothing in the server lists PRs in the background.
- The TUI reads the server every 5 s (app/tui/src/poll.rs:29): repos, cached PRs, GitHub data and `GET /api/notifications`.
- The action mark `▲` sits right of the PR number on a worktree row (app/tui/src/ui.rs:598).

## Goals

### Layout

1. Add a third pane, `[3]-PRs`, right of `[2]-Repos`.
2. Pane 1 takes 60% of the height. Panes 2 and 3 share the other 40%, side by side. Pane 2 keeps the width its columns need. Pane 3 fills the rest.
3. The `3` key focuses pane 3. A click in pane 3 focuses it and selects the line, like the other panes.

### PRs pane

4. Pane 3 shows the open PRs of the repo selected in pane 2, from the cached list. Moving the selection in pane 2 changes pane 3. Its title names the repo.
5. Pane 3 has the columns and keys of the PRs modal: `/` filter, Esc clears the filter, `c` checks out, `r` checks out and reviews, `o` opens, ↑↓ and `j`/`k` move. The selection stays on its PR across boards, as in the modal.
6. Pane 3 leaves out every PR whose branch a worktree of the repo holds. Pane 1 already lists those. The checkout mark column of the modal goes away, and `o` always opens the PR on GitHub. The PR count in pane 2 still counts every open PR.
6a. Before the repo's first listing, pane 3 shows a loading text. With no PRs left to show, it shows an empty text.
7. Enter on a repo line in pane 2 lists the repo's PRs fresh (`GET /api/prs?path=`) and shows them in pane 3. Focus moves to pane 3.
8. Enter on a main line in pane 1 selects the same repo in pane 2, lists its PRs fresh and moves focus to pane 3.
9. The fresh listing runs off the UI thread. The TUI stays responsive while it runs. A failed listing shows its error in the footer.
10. Remove the PRs modal: its state, its key handling, its drawing, its help section and its tests. Move the tests that still apply to pane 3.

### Server poller

11. A new server thread, `jam-board-prs`, lists the open PRs of each repo with `gh pr list`, as `list_prs` does, and stores them in the PR cache.
12. A new optional field on a `repos` entry, `prPollMinutes`, sets the interval in whole minutes. An integer. Without it, the interval is 5 minutes. Zero or a negative value turns polling off for that repo. Another type is a config error, as other fields do.
13. Each repo has a due time: its last poll plus its interval, times a random factor between 0.8 and 1.2. A repo with no poll yet is due at a random time within its first interval.
14. The thread wakes every 5 s. It polls at most one due repo per wake, the one due first. It keeps at least 10 s between the end of one poll and the start of the next.
15. The thread reads the config on each wake. A changed interval applies from the repo's next due time. A removed repo stops being polled.
16. A fresh listing from the TUI (Enter or Cmd-r) counts as a poll and moves the repo's due time.

### New PR marks

17. A new PR is an open PR whose number the server has not seen for that repo, authored by someone other than the configured `githubUser`.
18. The server keeps, per repo, the set of seen PR numbers and the set of new PR numbers. It persists both in `~/.jam-factory/pr-news.json`, next to `watches.json`.
19. Every listing, from the poller or from the TUI, updates the sets. Unseen numbers by other authors join the new set. All listed numbers join the seen set. New numbers that are no longer open leave the new set.
20. The first listing of a repo with no stored seen set only fills the seen set. It marks nothing.
21. `GET /api/notifications` adds `newPrs`: a list of `{ "repo": <main path>, "numbers": [<N>, ...] }`, one per repo with new PRs.
22. `POST /api/prs/seen?path=<main path>` empties the new set of that repo. It answers 204, or 404 for a path that is not a configured main checkout. It checks the origin as `POST /api/notifications/dismiss` does.
23. In pane 2, a repo with new PRs shows the orange `▲` right of its PR count, as the action mark sits right of a PR number.
24. In pane 3, each new PR shows the orange `▲` right of its number.
25. Esc on a repo line in pane 2 with new PRs calls `POST /api/prs/seen` and the marks clear on the next read.

### Docs

26. Update the TUI help page. Document `prPollMinutes` in the README's `repos` field list and its config line.
27. In `GLOSSARY.md`: replace **PRs modal** with **PRs pane**. Update **Repos pane** and **Main line**. Add **New PR mark**. Update **Filter**.

## Non-goals

- No change to Jam Board Desktop or the dashboard.
- No change to the review watches or the action mark on worktree rows.
- No new PR mark for PRs that are merged or closed between two polls without being seen.
- No configurable jitter, wake time or minimum gap.

## Constraints

- Only the server calls GitHub. The TUI reads the local server and may read it often.
- At most one background `gh pr list` runs at a time, and never two within 10 s.
- The server tests inject the runner, the clock and the random source, as the existing modules inject the runner and `now`.

## Approaches

- **A. A separate poller thread** (picked): its own thread with a due time per repo, jitter, one poll per wake and a minimum gap. It stays apart from the review watches, and a slow watch pass never delays it.
- **B. Inside the watch thread**: no new thread, but the watch loop already runs `gh` for every watched PR, so a slow pass delays the PR polls. It mixes two jobs.
- **C. Fixed offsets**: repo *i* of *N* polls at *i* × interval / *N*. No drift, and adding a repo shifts every slot.

## Decisions

- A new PR is one whose number the server has not seen, not a higher count. A PR can open while another merges, and the count stays the same.
- My own new PRs never raise a mark. I already know about them.
- Pane 3 marks each new PR, so a repo with many PRs shows which ones are new.
- Esc on the repo line in pane 2 dismisses the marks. Listing the PRs does not.
- Pane 3 hides checked-out PRs. Pane 1 already shows them.
- The poller is a separate server thread (approach A).

## Assumptions

- "New branches" in the request means new PRs.
- The config key is `prPollMinutes`. Zero disables polling, like a negative value.
- The first listing sets the baseline without a mark.
- The seen and new sets persist in `~/.jam-factory/pr-news.json`, so a PR opened while the server is down still gets a mark.
- Jitter is ×0.8 to ×1.2. The wake time is 5 s. The minimum gap is 10 s. Round 1 shortened them from 15 s and 60 s, which stretched each repo's interval once there were more than about 4 repos.
- Pane 2 keeps its content width and pane 3 fills the rest of the bottom row.
- Esc in pane 2 only dismisses. Pane 1 keeps Esc for its filter.
- A new PR that is checked out stays in the new set. Its mark still shows in pane 2, but pane 3 hides it.
- The TUI's existing 5 s read of `/api/notifications` carries the marks. No new TUI poll loop.
