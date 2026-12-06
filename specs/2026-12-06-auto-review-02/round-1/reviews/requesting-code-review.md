## Review: branch refresh (43fb45d..9264377)

I reviewed the whole diff in one pass. I read all of `refresh.rs`, the dashboard and test changes, the route wiring, the docs and the four skill copies. I also read the sibling code in `prs.rs` (checkout, `Head`, `Runner`), `submit.rs` (lock pattern), `git.rs` (`GitMode`) and the dashboard modal and key handlers.

Checks I ran:
- `cargo test -p jam-board-core --lib server::refresh`: 15/15 pass.
- `node --test core/dashboard/dashboard.test.cjs`: 490/490 pass.
- `cargo clippy -p jam-board-core --all-targets --locked -- -D warnings`: clean.
- `rustfmt --check` on `refresh.rs`: clean.
- The full core test run fails only the `pty` and `terminal` tests. My sandbox blocks PTYs, and those tests are unrelated to this diff.
- I replayed the refresh's git commands with real git: a bare "GitHub" repo with `refs/pull/12/head`, a linked worktree, then a force-push. The fetch, `rev-parse FETCH_HEAD`, the ancestor check and the reset all behave as the code expects under the `Safe` options. The scripts are `/private/tmp/claude-502/s/496995322472/scratchpad/repro.sh` and `/private/tmp/claude-502/s/496995322472/scratchpad/repro-keep.sh`.

### Strengths
- **Server-side and reusable.** `refresh_branch` is `pub` and takes an injected `Runner`. A global `REFRESH_LOCK` that recovers from poisoning serializes it. `a_second_refresh_waits_for_the_first` uses a gated runner to prove the serialization; removing the lock would fail it.
- **The server checks everything itself.** The route checks the origin, accepts only configured linked worktrees, and takes the branch from `git worktree list`. `refresh_branch` re-reads the PR state and the branch from `gh` instead of trusting the board.
- **Fetching `refs/pull/{pr}/head` from the base remote** handles same-repo and fork PRs with one code path, as `gh pr checkout` does.
- **The checks run in the right order.** The dirty check comes before any network call, and a fast-forward is preferred. A reset runs only when GitHub has the local head. That test is sound: if GitHub has the tip, it has every ancestor.
- **The client is careful.** It keeps a spinner per path and ignores a second press. A success shows nothing. The modal sets `textContent`, so there is no injection. The tests cover where the button and key appear, the worktree, GitHub and session items, terminals, Cmd, the spinner, a refresh on two worktrees, refusals and network errors.
- **Docs are complete.** The README, `GLOSSARY.md` (as `AGENTS.md` requires) and the shortcuts help are updated. All four skill copies got the same edits, and no `gh pr checkout {pr} --force` remains outside `specs/`.

### Issues

#### Critical (Must Fix)

**1. `reset --hard` destroys changes written after the dirty check** (must-fix, data loss)
- **Where:** `app/core/src/server/refresh.rs:171` (122-171). The `git status --porcelain` check runs at line 122. Three network calls follow: `gh pr view`, `git fetch` and `gh api`. These usually take 1–5 s. Then `git reset --hard` runs at line 171.
- **What goes wrong:** Anything written into the worktree during that gap is silently and permanently lost. Jam Board runs agents in worktree tabs, so this is a normal condition, not an exotic one. Example: a Claude tab in the worktree is editing a fix, or the user's editor (opened from the same card) autosaves while the spinner turns.
- **Evidence:** `repro.sh … --hard` runs clean status, fetch and the not-ancestor check, then writes `f.txt` and resets. The output is `after reset --hard: f.txt=[1]`, so the edit is gone. With `--keep`, the edit survives. When the file also changed in the new PR head, `repro-keep.sh` shows git refusing: `error: Entry 'f.txt' not uptodate. Cannot merge.` A commit made in the gap is also dropped from the branch, because `local_head` is stale. Only the reflog keeps it.
- **Why it matters:** "It never loses work" is the core promise of the spec.
- **Fix:**
  - Use `git reset --keep {pr_head}`. Git checks local changes atomically under the index lock.
  - Map its refusal to 409.
  - Just before the reset, check that `git rev-parse HEAD` still equals `local_head`.
  - Change the test at line 454 to pin `--keep`.
- **Out of scope:** the fast-forward path at line 155 is already safe, because `merge --ff-only` refuses to overwrite local changes.

#### Important (Should Fix)

**2. The PR head comes from `FETCH_HEAD` and is never compared with GitHub's `headRefOid`** (should-fix)
- **Where:** `refresh.rs:138` and `refresh.rs:34`.
- **What goes wrong:** The board can report success while the branch is not at the PR head, or after it moved to an unrelated commit. Three cases:
  - **(a) `FETCH_HEAD` gets overwritten.** Another fetch in the same worktree can run between lines 136 and 138. `/jam:review` Checks step 5 runs `git fetch {remote} {base}` in that worktree, and lazygit and IDEs auto-fetch. Then `pr_head` becomes the base branch's tip. The reset path follows, GitHub has the local head, and the branch is reset to `main`'s tip. The board shows success. The window is milliseconds, but the result is wrong and silent.
  - **(b) GitHub updates `refs/pull/N/head` some time after a push.** A refresh right after the author's force-push fetches the old head and reports `current`. `/jam:review` then blocks with "HEAD is not the PR head: refresh the branch on Jam Board".
  - **(c) `gh` and the fetch disagree on the repo.** Suppose `gh repo set-default` points at `origin` while an `upstream` remote exists. `gh pr view` then checks PR N of `origin`, but the fetch takes PR N of `upstream`. The branch is reset to another repo's PR head. Every retry repeats it.
- **Sibling code:** the `/jam:review` skill compares `HEAD` with `headRefOid`; the refresh does not.
- **Fix:** Add `headRefOid` to `VIEW_FIELDS`. After the fetch, refuse with 409 when `FETCH_HEAD` differs from it, for example "GitHub has not updated PR #N's head yet".

#### Minor (Nice to Have)

**3. Every `gh api` failure is reported as "commits GitHub does not have"** (nit)
- **Where:** `refresh.rs:165`.
- **What goes wrong:** A REST rate limit (403), an SSO or auth error, or a network failure produces "fix has commits GitHub does not have. A reset would lose them." Refusing is safe, but the message states something false. The appended stderr is the only hint.
- **Fix:** Treat only "No commit found" (422/404) as the refusal. Return other errors as 500 with the raw message.

### Questions (design, no concrete failure today)
- `refresh_branch` trusts the caller's `branch`. For the route this is correct, because the branch comes from `git worktree list`. A future auto-review caller could pass a recorded branch that differs from the worktree's HEAD. The branch check would then pass on the wrong name, and the HEAD branch would move. Should the function read `git symbolic-ref --short HEAD` itself?
- `Failure` carries HTTP status codes, but the function is meant for non-HTTP callers. Is that intended?

### Recommendations
- Add one real-git test: a bare remote with `refs/pull/12/head`, a force-push, `gh` stubbed and git run for real. The stub tests pin the arguments, and `checkouts()` already shows the pattern. This also gives the `--keep` fix a home.

### Declined to judge
- **No timeout on `git fetch`/`gh` while holding the global lock.** `prs.rs` checkout and `submit.rs` do the same. The server runs under launchd with no TTY, so credential prompts fail fast.
- **The `upstream`-else-`origin` remote convention itself.** The skill uses the same rule. Only its effect without a `headRefOid` check is reported, as issue 2.
- **Untracked files (such as `.idea/`) block the refresh.** The spec says to refuse on uncommitted changes, and the skill's dirty check does the same.
- **Multi-line refusal messages collapse to one line in the modal.** `#modal p` has no `pre-wrap`. `commit.rs:313` sends multi-line messages the same way.
- **`u` means a data refresh on the PRs and PR pages, but a git operation on the worktree page.** The spec chose `u`.
- **A pushed commit that the author's force-push dropped counts as "GitHub has it", so a reset drops it from the branch.** It stays recoverable by SHA and from the reflog. This matches the spec's "commits that a reset would lose".
- **Partial clones** (`GIT_NO_LAZY_FETCH=1` under `Safe` may fail the reset), **paused rebase or bisect states**, and a **`merge.verifySignatures` user config**. All are rare setups, and each fails loudly without loss.
- **The board does not reload other views after a success.** The spec says a success shows nothing more.
- **Spinning the arrow icon as the spinner.** Visual preference.
- **Commit `eb5bd7c`'s message describes the whole feature.** Commit messages are outside the code review, and the user squashes.

### Assessment

**Ready to merge?** With fixes

**Reasoning:** The design, wiring, tests and docs meet the plan, and the checks are well ordered. But the reset path can still destroy work written during its network calls, which breaks "never loses work"; `reset --keep` plus a HEAD re-check fixes it. Comparing the fetched head with `headRefOid` closes the silent wrong-head cases.
