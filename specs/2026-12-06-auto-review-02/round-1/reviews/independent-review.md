NEEDS WORK

## Findings

1. **must-fix**: `app/core/src/server/refresh.rs:122`. The dirty check can miss untracked files, and the reset path at `refresh.rs:171` then overwrites them.
   - **Rationale**: `git status --porcelain` follows the user's `status.showUntrackedFiles`. With `no`, untracked files print nothing. `git reset --hard` then silently replaces an untracked file at a path the new PR head tracks. This breaks the "never loses work" rule, and the claims in `GLOSSARY.md:66` and `README.md:258`.
   - **Sibling code**: `ensure_unchanged` in `app/core/src/server/commit.rs:263` passes `--untracked-files=all` for the same kind of check. This change does not.
   - **Trigger**: the fast-forward path is safe, because `merge --ff-only` refuses to overwrite untracked files. The reset path, after a rebase or force push, is not.
   - **Evidence, git experiment**: I built a repo with `status.showUntrackedFiles=no`, a branch diverged from the PR head, and an untracked `notes.txt` holding `MY LOCAL WORK`. The PR head tracks `notes.txt`. `git -c core.fsmonitor=false -c core.hooksPath=/dev/null status --porcelain` printed nothing. After `git reset --hard <pr>`, `notes.txt` held `pr version`. The local content was gone.
   - **Evidence, mutation the tests miss**: I changed `refresh.rs:125` to `if changes.lines().any(|line| !line.starts_with("??"))`, so the check ignores untracked files. All 15 `server::refresh` tests still pass. `refuses_uncommitted_changes` (`refresh.rs:475`) mixes a modified file with the untracked one, so no test pins a refusal on untracked files alone.

2. **should-fix**: `refresh.rs:180 (180-196)`. `refresh_branch` checks the caller's `branch` argument against the PR. It never checks the branch that is actually checked out in `worktree`.
   - **Rationale**: the requirement is to refuse "when the worktree's branch is not the PR's branch". The function is meant to be reused by a later auto-review flow. It resets whatever branch HEAD is on, as long as the caller passed the right name.
   - **Evidence, failing scenario**:
     1. A refresh of another worktree holds `REFRESH_LOCK`.
     2. The user presses `u` on `/o/r/fix`. `post_with` reads `branch = "fix"` from `git worktree list` (`refresh.rs:95-99`), then blocks on the lock (`refresh.rs:118`).
     3. In a tab, the user runs `git switch spike` in that worktree. `spike` is pushed.
     4. The lock is released. The status is clean. `check_pr` compares the PR branch with the stale `"fix"` and passes. `HEAD` is `spike`'s tip, which is not an ancestor of the PR head. GitHub has it, so `reset --hard` moves `spike` to PR #12's head.
   - **Impact**: no commit is lost, because GitHub has them. Still, the wrong branch is rewritten. A future caller that passes a stale branch name hits the same path.
   - **Possible fix**: compare `git symbolic-ref --short HEAD` with `branch` inside the lock.

3. **nit**: the message of commit `eb5bd7c` lists the route, the card button, `u`, the skill edits and the README and glossary changes. Those land in `b95622a`, `526fb8e` and `9264377`. `eb5bd7c` only adds `refresh.rs` and makes two items in `prs.rs` visible to the server module (`pub(super)`). This matters only if the commits are not squashed.

## Questions

- `refresh.rs:136-140` reads the PR head from `FETCH_HEAD`. That file belongs to the worktree, and any other `git fetch` in it can overwrite it between the fetch and the `rev-parse`. Examples are an IDE's background fetch, or `/jam:review` **Checks** step 5 (`git fetch {remote} {base}`). Nothing cross-checks the sha against `headRefOid` from `gh pr view`. Is that window accepted? A wrong sha there makes the reset target the wrong commit.
- `REFRESH_LOCK` is held across `git fetch`, `gh pr view` and `gh api`, with no timeout. If one of them hangs, for example on a credential prompt or a stalled network, every later refresh blocks. The card spinner then never ends until the server restarts. Is that acceptable for the planned auto-review caller?

## Verification

- **Target**: commits `43fb45d..9264377` on `octonato/auto-review` (no PR). I reviewed head `926437760efbd3eeb6360b985a05760e1912a1a6`.
- **Checks in the checkout**: the checkout was clean at head. I ran these:
  - `node --test app/core/dashboard/dashboard.test.cjs`: 490 passed, 0 failed.
  - `cargo fmt --all -- --check`: clean.
  - `cargo clippy --all-targets --locked -- -D warnings`: exit 0.
  - `cargo test --locked --all-targets`: all suites passed. That includes 288 tests in the `jam-board-core` lib, 15 of them in `server::refresh`.
- **Mutations**: the sandbox and the permission check refused `git worktree add`, because it writes under the main repository's `.git/worktrees`. Instead, I exported head with `git archive` into `$TMPDIR/review-mutation-20261206`. I cloned the build cache into it and ran `cargo test -p jam-board-core --lib server::refresh` there. I removed the copy afterwards.
  - Mutation 1: drop the lock guard at once with `drop(REFRESH_LOCK.lock()...)`. `a_second_refresh_waits_for_the_first` fails, so the tests catch it. The `let _ =` form does not compile, because of the `let_underscore_lock` lint.
  - Mutation 2: the dirty check ignores `??` lines. All 15 tests pass, so the tests miss it (finding 1).
- **Git experiment**: I ran a shell script against a temporary repo in the scratchpad (finding 1).
- **Not exercised**: real GitHub. All refresh tests stub `git` and `gh`. Nothing runs the fetch of `refs/pull/N/head`, or the `gh api repos/{owner}/{repo}/commits/{sha}` lookup of a head that a force push removed from the branch. The fork case is the one that needs it most: there, the base repo's API must return a commit that only the fork network holds.
- **Scope and rules**: every changed file belongs to the task. `GLOSSARY.md` defines **Branch refresh**, as the root `AGENTS.md` requires. All four `SKILL.md` copies carry the same edits, and none still mentions `gh pr checkout {pr} --force`. The existing test assertions changed only by addition: the card action list and the shortcuts table.
