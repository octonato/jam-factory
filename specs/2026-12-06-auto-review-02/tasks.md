# Tasks: session-20261206-0900-43fb45d

### T1: The `refresh_branch` function
- source: plan task 1
- status: done
- commit: .@eb5bd7c

**Files:**
- Create: `app/core/src/server/refresh.rs`
- Modify: `app/core/src/server/mod.rs` (add `pub mod refresh;` in alphabetical order)
- Modify: `app/core/src/server/prs.rs:288-329` (`Head` and `Head::local_branch` become `pub(super)`)
- Test: `app/core/src/server/refresh.rs` (`mod tests`)

**Interfaces:**
- Consumes: `prs::Runner` (`run`, `git`), `jam_factory_store::git::GitMode`, `prs::Head` (deserializes `headRefName`, `headRepositoryOwner`, `isCrossRepository`), `Head::local_branch() -> String`.
- Produces:
  ```rust
  #[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
  #[serde(rename_all = "kebab-case")]
  pub enum Outcome { Current, FastForward, Reset }

  #[derive(Debug, Clone, PartialEq, Eq)]
  pub struct Refreshed { pub outcome: Outcome, pub head: String }

  #[derive(Debug, Clone, PartialEq, Eq)]
  pub struct Failure { pub status: u16, pub message: String }

  pub fn refresh_branch(worktree: &Path, branch: &str, pr: u64, runner: &dyn Runner) -> Result<Refreshed, Failure>
  ```

The function runs these calls in `worktree`, in this order. Tests queue stub replies in this order.

| # | Call | Mode |
|---|---|---|
| 1 | `git status --porcelain` | Safe |
| 2 | `gh pr view {pr} --json state,headRefName,headRepositoryOwner,isCrossRepository` | — |
| 3 | `git remote` | Safe |
| 4 | `git fetch {remote} refs/pull/{pr}/head` | NoHooks |
| 5 | `git rev-parse FETCH_HEAD` → P, trimmed | Safe |
| 6 | `git rev-parse HEAD` → L, trimmed | Safe |
| 7 | `git merge-base --is-ancestor {L} {P}` | Safe |
| 8a | `git merge --ff-only {P}` | Safe |
| 8b | `gh api repos/{owner}/{repo}/commits/{L}`, then `git reset --hard {P}` | — / Safe |

Steps 1 and 2 each stop with a failure, as the spec's **The function** section says. Step 5 returns `Current` when L equals P, skipping 7 and 8. Step 7 failing means "not an ancestor". Every call failure outside step 7 and the `gh api` call is a 500 with the runner's error. A `gh pr view` output that does not parse is a 500 `Cannot parse the gh pr view output: {error}`.

- [ ] **Step 1: Write the failing tests**

Copy the queue `StubRunner` from `prs.rs` tests (`Call = (PathBuf, String, Vec<String>)`). Add `fn pr_json(state: &str, head: &str, owner: &str, cross: bool) -> String`. Use PR 12 and P = `aaa`, L = `bbb`. Match git calls by the tail of their args, since `git()` prepends the mode options.

```rust
#[test] fn returns_current_when_the_head_is_the_pr_head()
// replies: status "", pr_json("OPEN","fix","alice",false), "origin\nupstream\n", "", "aaa\n", "aaa\n"
// assert Ok(Refreshed { outcome: Current, head: "aaa" }); 6 calls
// call 4 args end with ["fetch", "upstream", "refs/pull/12/head"] and start with GitMode::NoHooks.options()

#[test] fn fast_forwards_when_the_head_is_an_ancestor()
// L "bbb\n"; merge-base Ok; merge Ok
// assert Ok(Refreshed { outcome: FastForward, head: "aaa" })
// call 7 ends with ["merge-base", "--is-ancestor", "bbb", "aaa"]; call 8 ends with ["merge", "--ff-only", "aaa"]

#[test] fn resets_when_github_has_the_head()
// merge-base Err(""); gh api Ok("{}"); reset Ok
// assert Ok(Refreshed { outcome: Reset, head: "aaa" })
// call 8 == ("gh", ["api", "repos/{owner}/{repo}/commits/bbb"]); call 9 ends with ["reset", "--hard", "aaa"]

#[test] fn refuses_commits_github_does_not_have()
// merge-base Err(""); gh api Err("HTTP 422: No commit found for SHA: bbb")
// assert Err(Failure { status: 409, message: "fix has commits GitHub does not have. A reset would lose them.\nHTTP 422: No commit found for SHA: bbb" }); 8 calls

#[test] fn refuses_uncommitted_changes()
// status Ok(" M src/a.rs\n?? b.txt\n")
// assert Err(Failure { status: 409, message: "The worktree has uncommitted changes:\n M src/a.rs\n?? b.txt" }); 1 call

#[test] fn refuses_a_pr_that_is_not_open()
// pr_json("MERGED", ...) → Err(409, "PR #12 is MERGED"); 2 calls

#[test] fn refuses_a_branch_that_is_not_the_prs()
// same-repo head "fix", branch "other" → Err(409, "other is not the branch of PR #12"); 2 calls
// cross-repo head "fix", owner "bob", branch "fix" → Err(409, "fix is not the branch of PR #12"); 2 calls
// cross-repo head "fix", owner "bob", branch "bob/fix" → Ok(Current) with the replies of the first test

#[test] fn fetches_from_origin_without_upstream()
// remote Ok("origin\n") → call 4 ends with ["fetch", "origin", "refs/pull/12/head"]

#[test] fn git_and_gh_failures_are_500()
// status Err("fatal: not a git repository") → Err(500, that text); 1 call
// gh pr view Err("not logged in") → Err(500, "not logged in"); 2 calls
// fetch Err("fatal: couldn't find remote ref") → Err(500, that text); 4 calls
// merge Err("merge failed") → Err(500, "merge failed")
// reset Err("reset failed") → Err(500, "reset failed")

#[test] fn a_second_refresh_waits_for_the_first()
// Follow the GatedRunner test in submit.rs: the first call blocks on its first runner call;
// a second thread's refresh makes no runner call until the first is released.
```

- [ ] **Step 2: Run the tests to verify they fail**

Run: `cargo test --locked -p jam-board-core refresh` in `app/`
Expected: compile errors, since `refresh_branch` does not exist.

- [ ] **Step 3: Implement `refresh_branch` in `app/core/src/server/refresh.rs`**

Hold `static REFRESH_LOCK: LazyLock<Mutex<()>>` for the whole call, recovering a poisoned lock with `PoisonError::into_inner` as `submit.rs` does. Deserialize step 2 into a local `#[derive(Deserialize)] struct ViewedPr { state: String, #[serde(flatten)] head: Head }`. Keep the porcelain's leading spaces: trim only the end. Add the license header and a `//!` line naming the route, as `submit.rs` does. Make `Head` and `local_branch` in `prs.rs` `pub(super)`.

- [ ] **Step 4: Run the tests to verify they pass**

Run: `cargo test --locked -p jam-board-core refresh` in `app/`
Expected: all `refresh` tests pass.

- [ ] **Step 5: Run the gates**

Run: `just test` and `just check` in `app/`
Expected: both pass.

### T2: The route
- source: plan task 2
- status: done
- commit: .@b95622a

**Files:**
- Modify: `app/core/src/server/refresh.rs` (add `post` and `post_with`)
- Modify: `app/core/src/server/api.rs:79-92` (new arm before `["", "api", "worktrees", ..]`, plus `use super::refresh;`)
- Modify: `app/core/src/server/worktrees.rs:378` (`linked_worktree` becomes `pub(super)`)
- Test: `app/core/src/server/refresh.rs` (`mod tests`)

**Interfaces:**
- Consumes: `refresh_branch`, `Refreshed`, `Failure`, `Outcome` from Task 1; `worktrees::linked_worktree(repos: &dyn RepoList, path: &Path) -> Option<(Repo, Worktree)>`; `api::{same_origin, segments, query_field, json_response}`; `prs::pr_number(target: &str) -> Option<u64>`.
- Produces:
  ```rust
  pub fn post(repos: &dyn RepoList, request: &Request) -> Response
  pub fn post_with(repos: &dyn RepoList, request: &Request, runner: &dyn Runner) -> Response
  ```
  `api::post` routes `["", "api", "worktrees", "refresh"]` to `refresh::post(repos, request)`.

- [ ] **Step 1: Write the failing tests**

Build a real main checkout and a linked worktree with git, as `worktrees.rs` tests do (`main_checkout`, then `git worktree add -q -b feature ../feature`). The repo list is a `RepoList` over the main checkout. The stub runner answers the refresh calls. Encode the path with `NON_ALPHANUMERIC`, and send `Host: 127.0.0.1:1`.

```rust
#[test] fn the_route_replies_the_outcome_and_the_head()
// branch "feature"; replies as Task 1's current test, with pr_json head "feature"
// assert status 200; body == {"outcome":"current","head":"aaa"}; call 1 dir == the worktree path

#[test] fn the_route_replies_a_failure_as_text()
// status Ok(" M a\n") → 409, body "The worktree has uncommitted changes:\n M a", content type text/plain

#[test] fn a_foreign_origin_is_403()
// Host "127.0.0.1:1", Origin "https://evil.example" → 403; no runner call

#[test] fn bad_input_is_404()
// no path; number "0"; number "x"; a path that is the main checkout; an unknown path → 404; no runner call

#[test] fn a_worktree_without_a_branch_is_409()
// `git -C worktree checkout -q --detach` → 409 "The worktree has no branch"; no runner call
```

- [ ] **Step 2: Run the tests to verify they fail**

Run: `cargo test --locked -p jam-board-core refresh` in `app/`
Expected: compile errors, since `post_with` does not exist.

- [ ] **Step 3: Implement `post` and `post_with`, the `api.rs` arm and `pub(super)` on `linked_worktree`**

`post` calls `post_with` with `SystemRunner { bin: None }`. `post_with` checks, in order: `same_origin` (403), the segments `["", "api", "worktrees", "refresh"]` (404), `query_field(target, "path")` (404), `pr_number` (404), `linked_worktree` (404), and the worktree's `branch` (409). It then calls `refresh_branch` with the worktree's path and branch. Serialize the 200 body with `json!({ "outcome": outcome, "head": head })`.

- [ ] **Step 4: Run the tests to verify they pass**

Run: `cargo test --locked -p jam-board-core refresh` in `app/`
Expected: all `refresh` tests pass.

- [ ] **Step 5: Run the gates**

Run: `just test` and `just check` in `app/`
Expected: both pass.

### T3: The board button, the `u` key, README and glossary
- source: plan task 3
- status: done
- commit: .@526fb8e

**Files:**
- Modify: `app/core/dashboard/dashboard.html` (constants near `REVIEW_ACTION` and `REVIEW_KEY`, `ACTION_ICONS`, `SHORTCUTS`, `worktreePrHtml`, `onWorktreeCardAction`, `worktreeKey`, `sessionKey`, a new `refreshBranch`)
- Modify: `app/core/dashboard/dashboard.test.cjs` (new tests after the Review button tests; `REFRESH_BRANCH_KEY` in the key-table test at line 1229)
- Modify: `README.md` (a paragraph after the one on starting a review, line 256)
- Modify: `GLOSSARY.md` (**Branch refresh** after **Submit**)

**Interfaces:**
- Consumes: the route of Task 2, `hasOpenPr(path)`, `worktreePr(repo, worktree)`, `findWorktree(path)`, `sessionWorktree(session)`, `tell(message)`, `actionButtons(actions)`.
- Produces:
  - `ACTION_ICONS['refresh-branch']`: an arrow pointing down onto a line, 16×16 stroke paths.
  - `REFRESH_BRANCH_ACTION = { action: 'refresh-branch', title: 'Refresh the branch to the PR head (u)', icon: ACTION_ICONS['refresh-branch'] }`
  - `REFRESH_BRANCH_KEY = 'u'`
  - `branchRefreshes`: a `Set` of the worktree paths whose refresh runs.
  - `async function refreshBranch(path)`: posts `api/worktrees/refresh?path=${encodeURIComponent(path)}&number=${pr.number}`. Does nothing while `branchRefreshes` holds `path`. On a reply that is not ok, or a rejected fetch, it calls `tell(\`Could not refresh ${branch}: ${text}\`)`, with `text` the trimmed reply text, else `${res.status} ${res.statusText}`, or `err.message` for a rejected fetch. Renders before and after the post.

`worktreePrHtml` shows `[REVIEW_ACTION, REFRESH_BRANCH_ACTION, ...worktreeActions()]`. While `branchRefreshes` holds the worktree's path, it shows `<span class="icon spinner" title="Refreshing the branch">…</span>` with the `refresh-branch` icon in place of the button. `worktreeKey` and `sessionKey` handle `u` as they handle `r`, without `confirmDiscard` and without navigation. `SHORTCUTS` lists `{ keys: ['u'], text: 'Refresh the branch to the PR head' }` after `r` in **Worktree page** and **Session item**.

- [ ] **Step 1: Write the failing tests**

Extend `reviewApp` with an optional `postReply` (default 204) so tests can answer the refresh POST, or hold it with a pending promise. Stub `tell` as the Submit tests do (`app.context.messages`).

```js
test('the worktree card offers Refresh branch after Review with an open PR')
// card HTML matches /data-action="review"[^]*data-action="refresh-branch" title="Refresh the branch to the PR head \(u\)"/
// pathA, a pending PR list and sdkMain have no data-action="refresh-branch"

test('the Refresh branch button posts the refresh')
// clickCard(app, 'refresh-branch') → posts == ['api/worktrees/refresh?path=%2Fs%2Fakka%2Fsdk%2Ffix-login&number=12']

test('u refreshes the branch from the worktree page and a session item')
// press 'u' on the worktree page → one post as above; hash unchanged
// on '#/o/r/main/s1' with sessionAt('s1', fixLogin.path) → one post; hash stays '#/o/r/main/s1'

test('u does nothing without an open PR')
// as 'r does nothing without an open PR': press returns false, no post

test('u in a terminal or with Cmd refreshes nothing')
// as 'r in a terminal or with Cmd starts no review': press returns false, no post

test('a running refresh shows a spinner and takes no second press')
// postReply pending → card has title="Refreshing the branch" and no data-action="refresh-branch"
// a second 'u' and a click send no post; resolve with 200 {"outcome":"current","head":"aaa"} → button back, messages == []

test('a running refresh leaves another worktree alone')
// refresh pending on fixLogin; navigate to a second linked worktree with an open PR → its card shows the button and 'u' posts

test('a refused refresh shows the reason')
// postReply 409 "PR #12 is MERGED" → messages == ['Could not refresh alice/fix-login: PR #12 is MERGED']; button back

test('a failed post shows the error')
// postReply rejects with new Error('offline') → messages == ['Could not refresh alice/fix-login: offline']; button back
```

Add `REFRESH_BRANCH_KEY` to the key-table test so **Worktree page** and **Session item** must list it.

- [ ] **Step 2: Run the tests to verify they fail**

Run: `node --test core/dashboard/dashboard.test.cjs` in `app/`
Expected: the new tests fail; the others pass.

- [ ] **Step 3: Implement the board changes**

Write the code as the Interfaces block says. Put `REFRESH_BRANCH_ACTION` after `REVIEW_ACTION` and `REFRESH_BRANCH_KEY` after `REVIEW_KEY`, each with a one-line comment.

- [ ] **Step 4: Write README and glossary**

`README.md`, after line 256: to refresh the branch, press `u` on the worktree page of a linked worktree whose branch has an open PR, or click the Refresh branch button on its card. Jam Board fetches the PR head. It fast-forwards the branch, leaves it when it is already there, or resets it after a rebase or a force push. It refuses on uncommitted changes, on a branch that is not the PR's, on a PR that is not open, and on commits GitHub does not have. A reset needs GitHub to know the local head.

`GLOSSARY.md`, after **Submit**, verbatim from the spec: `**Branch refresh**: The Jam Board action that brings a worktree's PR branch to the PR head. It fast-forwards the branch, or resets it after a rebase or a force push. It refuses when it would lose uncommitted changes or local commits.`

- [ ] **Step 5: Run the tests to verify they pass**

Run: `node --test core/dashboard/dashboard.test.cjs` in `app/`
Expected: all tests pass.

- [ ] **Step 6: Run the gates**

Run: `just test` and `just check` in `app/`
Expected: both pass.

### T4: `/jam:review` points to the branch refresh
- source: plan task 4
- status: done
- commit: .@9264377

**Files:**
- Modify: `claude-plugin/skills/review/SKILL.md` (**Checks** step 5, **Verify** step 2)
- Modify: `codex-plugin/skills/review/SKILL.md`, `gemini-plugin/skills/review/SKILL.md`, `antigravity-plugin/skills/review/SKILL.md` (the same lines)

**Interfaces:**
- Consumes: the key and the board action of Task 3, by name only.
- Produces: nothing code depends on.

- [ ] **Step 1: Edit the Claude skill**

In **Verify** step 2, keep `git pull --ff-only`. Replace the reasons:
- `git pull failed: run gh pr checkout {pr} --force` → `git pull failed: refresh the branch on Jam Board (u on the worktree page)`
- `HEAD is not the PR head: run gh pr checkout {pr} --force` → `HEAD is not the PR head: refresh the branch on Jam Board (u on the worktree page)`

In **Checks** step 5, replace "and that `git pull --ff-only` brings in the PR's new commits" with "and that refreshing the branch on Jam Board (`u` on the worktree page) brings in the PR's new commits".

- [ ] **Step 2: Apply the same edits to the three other copies**

Find the lines with `grep -n "gh pr checkout {pr} --force\|git pull --ff-only. brings" {copy}`. Change only lines that hold the same text. Leave a copy's other drift alone.

- [ ] **Step 3: Verify no copy keeps the old reasons**

Run: `grep -rn "run gh pr checkout {pr} --force" claude-plugin codex-plugin gemini-plugin antigravity-plugin`
Expected: no output.

### T5: The dirty check misses untracked files when `status.showUntrackedFiles=no`
- source: round 1 F1
- status: done
- commit: .@265fa93

**Problem:** `git status --porcelain` follows the user's `status.showUntrackedFiles`. With `no` in the global or repo config, it prints nothing for untracked files. `GitMode::Safe` drops only the system config (app/store/src/git.rs:31). The reset then overwrites an untracked file at a path that the new PR head tracks. `refuses_uncommitted_changes` mixes a modified file with the untracked one, so no test pins a refusal on untracked files alone.

**Location:** app/core/src/server/refresh.rs:122

**Suggested fix:** Pass `--untracked-files=all`, as `ensure_unchanged` in app/core/src/server/commit.rs:263 does. Add a test whose status reply holds only a `??` line, and pin the flag in the expected calls.

### T6: `reset --hard` discards changes written after the dirty check
- source: round 1 F2
- status: done
- commit: .@e9f2673

**Problem:** The dirty check runs at refresh.rs:122. Then `gh pr view`, `git fetch` and `gh api` run, which take seconds. `git reset --hard` at refresh.rs:171 then discards every edit to a tracked file written in that gap, for example by an agent or an editor in the same worktree. A commit made in the gap also drops off the branch, because `local_head` is stale.

**Location:** app/core/src/server/refresh.rs:171

**Suggested fix:** Use `git reset --keep {pr_head}`. Git then checks local changes under the index lock, and refuses instead of discarding them. Map that refusal to 409. Just before the reset, read `git rev-parse HEAD` again and refuse with 409 when it differs from `local_head`. Change the test at refresh.rs:454 to pin `--keep`, and add tests for both refusals.

### T7: The PR head comes from `FETCH_HEAD` with no check against `headRefOid`
- source: round 1 F3
- status: done
- commit: .@18e703c

**Problem:** refresh.rs:138 reads the PR head from the worktree's `FETCH_HEAD`. Any other fetch in that worktree that ends between the fetch and the `rev-parse` replaces it, for example an IDE auto-fetch or `/jam:review` **Checks** step 5. Nothing compares the sha with the PR's `headRefOid`. The refresh then moves the branch to the wrong commit and reports success. The same gap hides a `refs/pull/N/head` that GitHub has not updated yet after a push.

**Location:** app/core/src/server/refresh.rs:138

**Suggested fix:** Add `headRefOid` to `VIEW_FIELDS`. After the fetch, refuse with 409 when the fetched sha differs from it. Add a test for the mismatch.

### T8: `refresh_branch` checks the caller's branch name, not the branch that HEAD is on
- source: round 1 F4
- status: done
- commit: .@ecb262a

**Problem:** `check_pr` compares the PR's branch with the `branch` argument. Nothing reads the branch that HEAD is on in `worktree`. When the two differ, for example after a `git switch` while the refresh waits on the lock, the merge at refresh.rs:155 or the reset at refresh.rs:171 moves whatever branch HEAD is on. The sibling check in app/core/src/server/commit.rs:185 (185-200) compares `rev-parse --abbrev-ref HEAD` with the branch.

**Location:** app/core/src/server/refresh.rs:180

**Suggested fix:** Inside the lock, read the branch HEAD is on (`git symbolic-ref --short HEAD`, or `rev-parse --abbrev-ref HEAD` as commit.rs does). Refuse with 409 when it differs from `branch`. Add a test for the mismatch.
