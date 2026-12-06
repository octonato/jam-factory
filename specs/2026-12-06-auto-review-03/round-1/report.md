# Verify: 11ac6c4..5359cec

- target: 11ac6c4..5359cec
- repo: /Users/renato/Sources/octonato/jam-factory/auto-review
- branch: octonato/auto-review
- head: 5359cec
- pr: none
- run: factory:octonato/jam-factory/auto-review/session-20261206-1554-11ac6c4/round-1/

## Reviewers

- jam:independent-reviewer: 1509 changed lines
- superpowers:requesting-code-review: 1509 changed lines

## Findings

### F1: A refresh can show the dot it should clear
- severity: **should-fix**
- location: app/core/src/server/refresh.rs:113
- source: **jam:independent-reviewer, superpowers:requesting-code-review**

After a refresh, `post_with` stores the new local HEAD but keeps the PR head from the last poll. When the author pushed after that poll, the worktree now holds the newest head, yet the dot shows for up to 5 minutes. This breaks the README promise "`u` clears the dot by refreshing the branch" (README.md:260).

**Evidence:** Both reviewers ran a probe test. The watch holds head `bbb` and the local HEAD is `bbb`, so no dot shows. `post_with` then fast-forwards to the PR head `aaa` and returns 200. `notifications()` now returns one entry with `head: "bbb"`. The test `a_refresh_clears_the_worktree_notification` covers only a refresh to the head the watch already holds.

**Suggested fix:** `refresh_branch` returns the fresh PR head on every success path. Store it as the `head` of the worktree's watch for that PR, next to `set_local_head`. Add the probe as a regression test.

### F2: The dot shows when the worktree is ahead of the PR head
- severity: **should-fix**
- location: app/core/src/server/watch.rs:115
- source: **superpowers:requesting-code-review, jam:independent-reviewer**

The rule is `head != local`, so any difference shows the dot. README.md:260 and GLOSSARY.md:70 say the dot shows when the PR head moves past the worktree's HEAD. A worktree ahead of the recorded head shows "New commits" although nobody pushed.

**Evidence:** Two failing scenarios, read from the code.
- `/jam:review --fix` on a review session commits fixes in the worktree and does not push (claude-plugin/skills/review/SKILL.md:192). Within 5 s, `scan` reads the new HEAD (watch.rs:158). It differs from the GitHub head, so a "New commits on PR #N" dot shows. It stays until the user pushes and the next poll runs, or dismisses it.
- The author pushes C after the poll recorded B. The review skill's verify step runs `git pull --ff-only` (SKILL.md:142), or the user pulls in a terminal. The local HEAD is C and the watch holds B, so the dot shows for up to 5 minutes.

**Suggested fix:** Notify only when the PR head is not in the worktree's history. During `scan`, run `git merge-base --is-ancestor <head> HEAD` for each watch with a head, and skip its notification when the command succeeds. A pushed head that is not fetched yet makes the command fail, so a real push still shows the dot.

### F3: One worktree with two watched PRs shows a false dot that `x` cannot clear
- severity: **should-fix**
- location: app/core/src/server/watch.rs:132
- source: **superpowers:requesting-code-review**

The review skill tells the user to run `gh pr checkout {pr}` in the current worktree (SKILL.md:99). Reviewing PR 12 and then PR 13 in worktree W leaves two live review sessions on W. `register` dedups by repo and number only (watch.rs:218), so W gets a watch for each PR. The notify rule, the card and `dismiss` all assume one watch per worktree.

**Evidence:** Read from the code, and confirmed by a probe test.
- Watch 12 compares PR 12's head with W's HEAD, which now holds PR 13. A dot shows although nobody pushed to PR 12.
- The card button reads "New commits on PR #13". `dismissAction` takes the number from the worktree's PR, not from the notification (app/core/dashboard/dashboard.html:2379).
- `dismiss` always picks the first watch on W (watch.rs:132). After watch 12 is dismissed, a push to PR 13 shows a dot that `x` cannot clear. The server dismisses watch 12 again and returns 204. The client hides the dot (dashboard.html:5473), and the next 2 s poll brings it back.
- The probe set watch 42 as dismissed and watch 43 as notifying, both on `/m-fix`. After `dismiss("/m-fix")`, watch 43's notification was still there.

**Suggested fix:** Notify only while the worktree holds the PR's branch, for example by storing the branch in the watch. Make the dismiss POST carry the PR number with the path. Each notification already has `number`.

### F4: An ended watch comes back and polls GitHub every 5 s
- severity: **should-fix**
- location: app/core/src/server/watch.rs:185
- source: **jam:independent-reviewer, superpowers:requesting-code-review**

`poll_main` ends the watch of a merged or closed PR (watch.rs:247). `register` skips only archived sessions and missing worktrees, so the next `scan` adds the watch again and returns `added = true`. `run` then polls GitHub at once (watch.rs:341), the poll ends the watch again, and the cycle repeats every 5 s. It stops only when the user archives the session or removes the worktree, and neither step is required after a merge.

**Evidence:** Both reviewers ran a probe test. It scans a live review session of PR 12, then polls with `gh pr list` replying `[]` and `gh pr view` replying `MERGED`. The watch list is then empty. A second `scan` returns `true` and lists `Watch { number: 12, head: None, .. }` again. `list_prs` runs `gh` on every call and `PrCache` only stores the result (app/core/src/server/prs.rs:479). Each cycle therefore runs `gh pr list` (100 PRs, 17 fields) and `gh pr view`, and rewrites `~/.jam-factory/watches.json` twice. That is about 1,440 `gh pr list` calls per hour for each merged PR. A few such PRs can use up the user's GitHub API budget, which also breaks the PRs page.

**Suggested fix:** Keep an ended watch as a tombstone, for example `ended: true` in the file, so `register` skips it. Drop the tombstone when its worktree is removed. Add the probe as a regression test.

### F5: The README and the glossary say every live review session gets a watch
- severity: **nit**
- location: README.md:260
- source: **jam:independent-reviewer, superpowers:requesting-code-review**

README.md:260 says "Any live review session watches its PR". GLOSSARY.md:68 defines a Watch as "the server's record of a PR with a live review session". `register` watches only sessions on a linked worktree of a configured main checkout. A review on a main checkout gets no watch, as the test `other_sessions_register_nothing` shows. An archived session also keeps its watch.

**Suggested fix:** In the README, write "A live review session on a linked worktree watches its PR". In the glossary, define a Watch as the server's record of a PR reviewed in a review session on a linked worktree.

### F7: Dismiss can hide a head the user never saw
- severity: **nit**
- location: app/core/src/server/watch.rs:133
- source: **superpowers:requesting-code-review**

`dismiss` stores the server's current head, not the head the user saw. A poll can record head C in the 2 s between the dashboard's last load and the user's `x` on the dot for B. Then C is dismissed, and its dot never shows.

**Suggested fix:** Send the notification's `head` in the dismiss POST, and store that head as `dismissed`.

### F9: A watched PR outside the first 100 open PRs never notifies
- severity: **nit**
- location: app/core/src/server/watch.rs:247
- source: **jam:independent-reviewer, superpowers:requesting-code-review**

`poll_main` finds heads in `gh pr list --limit 100` (prs.rs:485). For a PR outside that list, `is_closed` runs `gh pr view --json state` on every poll and drops the head. The dot never shows for that PR, on the worktree card or on the repo tile.

**Suggested fix:** Ask `gh pr view` for `state,headRefOid`. Store the head when the state is `OPEN`. This costs no extra call.

### F10: No test covers the watch loop
- severity: **nit**
- location: app/core/src/server/watch.rs:332
- source: **superpowers:requesting-code-review, jam:independent-reviewer**

No test runs `run`: the 5 s scan, the poll after a new watch, the 5-minute poll and the stop flag. The server starts the thread only when `watches_file()` is `Some` (app/core/src/server/mod.rs:109), and test repo lists return `None`. Dropping `added ||` at watch.rs:341 passes every test. That branch fetches a new watch's head within seconds instead of up to 5 minutes later.

**Suggested fix:** Extract one loop step with an injected clock. Test the poll after a new watch, the 5-minute poll and the stop flag.

## Dropped

- F6: The README names `x` only on the worktree page: fails rule 3: the README text for `u` and `r` also names only the worktree page, though both keys work on session items too (dashboard.html:6342, dashboard.html:6350).
- F8: The watch thread runs `git worktree list` every 5 s for each unwatched live review session (watch.rs:195): fails rule 3: the dashboard polls `api/repos` every 2 s, and `repos_json` runs `git worktree list` in every configured repo on each call (app/core/src/server/repos.rs:290, repos.rs:247).

## Open questions

- Q1 (F2): Is `head != local` the intended rule? Or should the dot show only when the PR head moved past the worktree's HEAD, as README.md:260 and GLOSSARY.md:70 say?
- Q2 (F10): No test covers the `run` loop: the 5 s scan, the poll after a new watch, and the stop flag. Should it get one?
- Q3 (F4): Should a watch stay ended after its PR is merged or closed, while the review session is still live? Or should the merge archive the review session?
- Q4 (F3): When a reviewed worktree checks out another PR, should the old PR's watch end?
- Q5 (F5): Should archiving a review session end its watch? Today the watch lasts until the PR ends or the worktree is removed.
