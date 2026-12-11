## Review: 1fe933d..HEAD (3 commits, TUI table with sections, row stats, Rex mark, status)

I reviewed the whole diff in one pass. I ran the gates in a throwaway worktree at HEAD, which I have since removed. The checkout is untouched.
- `jam-board-tui`: 78 tests pass.
- `jam-board-core` lib: 354 tests pass.
- `clippy --all-targets -D warnings` and `fmt --check` are clean.
- One integration test, `port_is_free_after_drop` in `app/core/tests/server.rs`, failed once in the parallel run and passed when run alone. It is a port race and unrelated to this diff.

### Strengths
- The status logic is small and well tested. `Row::status`, `title` and `lines` in `app/tui/src/board.rs:58` match the spec's columns. `status_follows_the_spec_order` checks the order.
- `holds_work` in `app/core/src/server/worktrees.rs:415` handles the "fresh worktree is not merged" rule. It requires the tip to be off the target's first-parent history. Real-git tests cover four cases: fresh, squash merge, merge commit and unmerged.
- The selection maps through `table_index`, so section headers can never be selected (`app/tui/src/ui.rs:112`). A test renders the screen and checks the reversed line.
- The change is backward compatible. `merged` and `review_requested` use `#[serde(default)]`, so a new TUI still works against an old server after `just install-board`.
- Rex labels reuse `rex::label`, which `t` also uses, so the Rex mark and the session opened by `t` always agree. Moving the author onto `Row` keeps the old author rule.
- `GLOSSARY.md` gets entries for "Rex mark" and "PR status", as `AGENTS.md` requires.

### Issues

#### Critical (Must Fix)
None.

#### Important (Should Fix)

**1. Every stats read now writes loose commit objects into each main checkout's repo.**
- Where: `app/core/src/server/worktrees.rs:129` calls `holds_work` (`:415`). That calls `holds` → `squashed` (`:448`), which runs `git commit-tree` (`:463`).
- When: for every worktree whose tip is not an ancestor of the target. That covers all unmerged worktrees with commits and all squash-merged ones. It runs once for `HEAD` and once for `@{upstream}`.
- Before: `squashed` ran only on demand (the Desktop delete flow). Now the TUI polls stats every 30 s (`app/tui/src/poll.rs:33`).
- Why it grows: the commit object holds the current timestamp, so each call creates a new object. My script repeats `squashed`'s git calls on a scratch repo, and each read added one object:
  ```
  before: 5 objects, 20 kilobytes
  after read 1: 6 objects, 24 kilobytes
  after read 2: 7 objects, 28 kilobytes
  after read 3: 8 objects, 32 kilobytes
  ```
- Effect: about 240 unreachable loose objects per hour per unmerged worktree when the main checkout has an upstream. With 10 such worktrees, `gc.auto` (6700 loose objects) trips in about 3 hours. Git then runs background gc repeatedly, or on older git prints the "too many unreachable loose objects" warning.
- Extra cost: each read also runs `git cherry`, which computes patch-ids for every target commit since the fork. That is costly for old branches on busy repos, and Desktop's stats load now pays it too.
- Fix:
  - Make `commit-tree` deterministic by setting `GIT_AUTHOR_DATE` and `GIT_COMMITTER_DATE` to a fixed value, such as the tip's commit date. Repeat calls then reuse one object.
  - Or cache `merged` per (tip sha, target sha) in the server.

**2. `approved` uses GitHub's review decision, not "someone approved".**
- Where: `app/tui/src/board.rs:67` checks `pr.review == Review::Approved`. The server sets that from `reviewDecision` (`app/core/src/server/prs.rs:270`).
- Scenario: a repo needs 2 approvals and bob approved once. The decision is `REVIEW_REQUIRED`, so the row shows `to review` or `review requested`, not `approved`.
- The same happens when one reviewer approved and another requested changes (`CHANGES_REQUESTED`).
- The spec defines `approved` as "someone approved". The server reply already has `reviewers[].state == "approved"`, but `app/tui/src/model.rs:54` does not read it.
- Please confirm which meaning you want. If it is "someone approved", read `reviewers` and test `REVIEW_REQUIRED` plus one approval.

**3. A read-only poll can start a Rex server.**
- Where: `app/tui/src/poll.rs:130` runs `rex api call session.list` every 5 s, through `call` (`app/tui/src/rex.rs:207`).
- Cause: `rex api call --help` documents `--autostart  start a missing local server (default true)`.
- Effect: opening jam-board-tui with no Rex server starts one. If you stop it, the TUI starts it again within 5 s. Pressing `t` should start a server; showing a mark should not.
- Fix: pass `--autostart=false` in `session_labels`. The poll test's argument check (`args[..3]`) still holds if the flag goes at the end.

**4. The new `@{upstream}` path of `holds_work` has no test.**
- The new tests build main checkouts with no remote (`main_checkout`, `worktrees.rs:555`). Deleting `"@{upstream}"` from `holds_work` (`:427`) leaves every test green.
- This path matters in practice: after a fetch, a squash merge on GitHub shows up in the upstream first.
- The `track_remote` helper (`:691`) already exists, and `removes_a_worktree_merged_into_the_upstream_only` (`:1484`) shows the pattern.
- Add two tests:
  - A fresh worktree stays not merged when the upstream is ahead.
  - A branch squash-merged only into the upstream shows `merged: true`.

#### Minor (Nice to Have)

1. **A fast-forward merged branch never shows `merged`.** `holds_work` cannot tell a fast-forward merged tip from a fresh worktree, since both sit on first-parent history. A scratch-repo check confirms it: after `git merge --ff-only fix`, it reports "holds: yes, on first-parent: yes → merged=false". GitHub merges always create new SHAs, so this only affects local ff merges or direct pushes. One option: treat a branch whose reflog holds only its "Created from" entry as fresh.
2. **The first board waits for every repo's stats.** `read_stats` runs inside the first `cycle` (`poll.rs:123`), sequentially, with a 120 s timeout per repo, before the first `Snapshot`. The base commit 1fe933d made startup fast, and this partly undoes it. Defer the first stats read to the second cycle, or send a snapshot first.
3. **The two panes size their columns separately, so columns do not line up across the stacked panes.** I rendered the test board at 100 columns. Title, Status and Diff start at different positions in My work and Reviews. The commit title says "one table", so check whether shared widths were intended.
4. **Stale doc comment.** The `Action::RefreshPrs` doc (`app/tui/src/app.rs:47`) still says "Lists the PRs of every repo now". `r` now also re-reads the stats.
5. **Stats entries are never removed** (`poll.rs:162`, `extend`). A worktree re-created at a removed one's path shows the old title, diff and `merged` for up to 30 s.

### Recommendations
- Fix 1 and 3 before daily use. Both are side effects of polling, not display bugs.
- `Action::Rex { author, row }` now carries the author twice (`row.author`). Dropping the separate field would simplify it.
- Plan question: the spec puts the Rex indicator first, but also says the orange dot stays "at the start of the line". The code follows the column order, so the dot is now the second glyph.

### Declined to judge
- `merged` only sees what the main checkout's `HEAD` and `@{upstream}` hold, and nothing fetches. A GitHub merge shows only after a fetch or pull. The spec says "merged into the main checkout", and Desktop's delete check does the same.
- A rebase-merged PR with several commits never counts as merged. This limitation is in the existing `holds`/`squashed`.
- A merged worktree with uncommitted edits still shows `merged`. The spec talks about branch work, and `git worktree remove` refuses dirty trees.
- At 80 columns the Title column shrinks to 1–3 characters. The fill-the-title width scheme predates this diff and the spec says nothing about narrow terminals.
- Rex labels use only the last branch segment, so labels can collide. That label scheme predates this diff (`rex::label`).
- When a reviewed PR closes, its row moves to My work under my name and loses its Rex mark. The pane and author rules predate this diff.
- The Rex mark matches by label, not by the session's working folder. It uses the same convention as `t`.

### Assessment

**Ready to merge?** With fixes

**Reasoning:** The TUI side meets the spec, is well tested, and all gates pass. The server change makes each 30 s stats poll write a loose git object per target and unmerged worktree, and the Rex poll can start a server. `approved` probably misses the "someone approved" definition, and the upstream path has no test.
