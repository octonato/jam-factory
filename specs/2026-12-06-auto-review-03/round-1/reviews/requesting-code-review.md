## Review: new-commit notifications (11ac6c4..5359cec, 4 commits)

I reviewed the whole diff in one pass: server, dashboard, tests and docs. I ran the gates on an exported copy of 5359cec in the scratchpad. The node tests passed 498 of 498. `cargo test --locked --all-targets`, `cargo fmt --check` and `cargo clippy -D warnings` all pass. I confirmed the three main findings below with throwaway probe tests in that copy, then deleted the copy. The checkout was not touched, and `git status` is clean.

### Strengths
- The design is clean. Watch state lives in one place (`app/core/src/server/watch.rs`) behind one lock. `update()` saves only when the list changed. The file is written atomically, through a temp file and a rename.
- `poll_main` changes only the fields it owns, under the lock. A dismiss that runs during a GitHub poll is never lost.
- The notify rule is small and tested on its own (`the_notify_rule`). Dismiss survives a reload and a scan, and the tests prove it.
- Failure handling is sound. A corrupt or missing file starts empty. A failed save keeps the in-memory state. A failed `gh` or `git` call changes nothing, and tests cover each of these.
- The dashboard work is complete:
  - The dot shows on the repo tile (with the PR count in its title), on the PR row, and as a card button.
  - `x` works on the worktree page, the GitHub tab and session items.
  - A failed dismiss tells the user why. A failed notifications load keeps the last list.
  - The shortcuts help lists `x`. All of this is tested.
- `refresh.rs` clears the dot at once by storing the refreshed HEAD.

### Issues

#### Critical (Must Fix)
None.

#### Important (Should Fix)

**1. An ended watch comes back 5 s later and hits GitHub every 5 s.** `app/core/src/server/watch.rs:185 (185-230)`, `:247`, `:341`
- **What goes wrong:**
  1. `poll_main` drops the watch of a merged or closed PR.
  2. The review session is still live and the worktree still exists, so the next `scan` re-adds the watch through `register`.
  3. `register` returns `added = true`, so `run` calls `poll_github` at once. That runs `gh pr list` on every watched repo, then `gh pr view N`.
  4. That poll finds the PR merged and drops the watch again. The cycle repeats every 5 s.
- **When it happens:** after almost every merged review, until the user archives the session or removes the worktree. Neither step is required.
- **Cost:** at least 2 `gh` calls every 5 s for each such PR, about 1,440 per hour. A few of these use up the user's GitHub GraphQL rate limit, which breaks the PRs page and other `gh` use. `watches.json` is also rewritten twice every 5 s.
- **The spec:** it says the watch ends when the PR is merged or closed. Here it does not stay ended.
- **Evidence:** a probe test did scan, then poll with `MERGED`, then scan again. The second `scan` returned `true` and re-added PR 12 with `head: None`.
- **Fix:** keep ended watches as tombstones, for example `ended: true` in the file, so `register` skips them. Drop the tombstone when the worktree is removed.

**2. The dot shows when the worktree is at or ahead of a head the poll has not seen yet.** `watch.rs:115` (`head != local`)
- **The cause:** the rule fires on any difference, not on "the PR head moved past the worktree".
- **Scenario (a), on the main path:**
  1. The author pushes C. The last poll recorded B, and the worktree holds B.
  2. The user hears about the push (by email or Slack) and presses `u` before the next 5-minute poll. Or they start a new `/jam:review` round, which runs `git pull --ff-only`.
  3. Local becomes C while the watch still holds B, so a "New commits" dot appears right after the refresh. It lasts up to 5 minutes.
  - This breaks "Refreshing the branch to the PR head clears the dot".
  - **Evidence:** a probe in `refresh.rs` set watch head `bbb` and local `bbb`, then refreshed to the PR head `aaa`. `notifications()` then returned one entry, with `head: "bbb"`.
- **Scenario (b):** `/jam:review --fix` on a review session commits fixes in the worktree. The skill says so in `claude-plugin/skills/review/SKILL.md:192`. Local is then ahead of GitHub, and a "New commits on PR #N" dot shows although nobody pushed. It stays until the user pushes and the next poll runs, or until they dismiss it.
- **Fix:**
  - In `refresh::post_with`, also store the fetched PR head as the watch's `head`.
  - In `scan`, do not notify when `git merge-base --is-ancestor <head> HEAD` succeeds. That means the worktree already holds the GitHub head. When the head is a new push that has not been fetched, the command fails, so the dot still shows.

**3. One worktree with two watched PRs gives a false dot that cannot be dismissed.** `watch.rs:132` (dismiss takes the first watch with that worktree), `:115`. Also `app/core/dashboard/dashboard.html:2379` and `:2093`.
- **How it happens:**
  - The review skill tells the user to run `gh pr checkout {pr}` in the current worktree when its branch is not the PR's (`SKILL.md:99`). Reviewing PR 12 and then PR 13 in worktree W leaves two live review sessions with `worktree: W`.
  - `register` dedups only by repo and number, so both PRs get a watch on W.
- **Effects:**
  - Watch 12 compares PR 12's GitHub head with W's HEAD, which is now PR 13's. A dot shows for PR 12 although nobody pushed.
  - The card labels the dot "New commits on PR #13", because it takes the number from the worktree's PR, not from the notification.
  - Once watch 12 is dismissed, a later push to PR 13 shows a dot that `x` cannot clear. `dismiss` hits watch 12 again and returns 204. The client hides the dot, and the next 2-second poll brings it back.
- **Evidence:** a probe with watch 42 dismissed and watch 43 notifying on `/m-fix` called `dismiss("/m-fix")`. Watch 43's notification was still there afterwards.
- **Fix:** store the PR's branch in the watch, and notify only while the worktree holds that branch. Make dismiss target the worktree and the PR number; the dashboard already has `number` in each notification.

#### Minor (Nice to Have)
- **`run()` has no test.** `watch.rs:332 (332-348)` is untested. Dropping `added ||` at `:341` passes every test, yet that branch is what fetches a new session's head within seconds rather than up to 5 minutes later. Extract one loop step with an injected clock and test it.
- **Repos with more than 100 open PRs.** `watch.rs:247`: `gh pr list --limit 100` leaves out older PRs. For those, `is_closed` runs `gh pr view` every poll and throws away the head, so the dot never shows. Asking `gh pr view` for `state,headRefOid` and storing the head when the PR is `OPEN` costs no extra call.
- **Dismiss can hide a head the user never saw.** `watch.rs:133` dismisses the server's current head. If a poll records head C within the 2 s before the user presses `x` on the dot for B, C is dismissed unseen. Sending the `head` from the notification in the POST closes the gap.
- **Repeated `git worktree list` runs.** `watch.rs:195 (195-202)`: each live review session without a watch on exactly the same path string runs `linked_worktree` every 5 s. That runs `git worktree list` in every configured repo. This covers reviews on a main checkout, a second worktree for the same PR, and a session path with a trailing slash.
- **Glossary wording.** `GLOSSARY.md:68` defines a Watch as "a PR with a live review session". Archived sessions keep their watch, so "a PR reviewed in a live review session on a linked worktree" is more accurate. AGENTS.md asks that a definition state what the term is.
- **README wording.** `README.md:260` says "Any live review session watches its PR". A review on a main checkout watches nothing. Add "on a linked worktree".

### Recommendations
- Fix 1 first. It is a running cost that starts after every merged review.
- Fixes 2 and 3 share a cause: the rule compares SHAs without knowing which branch the worktree holds or which way the commits go. One change to the rule can cover both: same branch, plus the GitHub head not contained in HEAD.
- Add a regression test for each fix. Each probe described above makes a ready-made test.

### Declined to judge
- An exact path match between the session's `worktree` and `git worktree list`, so a symlinked root gets no watch: `linked_worktree` and `is_worktree` already match this way.
- Gaps in route wiring tests. The dismiss POST through `api::post` has no integration test, but the refresh route has none either.
- Polling `list_sessions` every 5 s through the MCP store: the dashboard already polls `api/sessions` every 2 s.
- No log line when `gh` fails in the watch thread: the spec says nothing on it, and the PRs page already shows `gh` errors.
- Watches of a repo removed from the config stay unpolled until their worktree goes: the spec does not cover config edits.
- A dismiss 404 reads "Not Found" with no detail: sibling routes use `Response::error(404)` the same way.
- The README does not mention `x` on session items: its `u` and `r` text leaves them out too.
- The server does not join the watch thread on drop, so it ends within 5 s: no visible effect.

### Assessment

**Ready to merge?** With fixes

**Reasoning:** The feature is well built and its tests pass, but finding 1 sends at least 2 `gh` calls every 5 s for each merged PR that still has a live review session and a worktree. Findings 2 and 3 show false dots on common review paths: a refresh before the poll, `--fix` commits, and a reused worktree. Those undercut the feature's one promise: a dot means the author pushed.
