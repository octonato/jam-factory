# Spec: refresh a PR branch from the board

## Problem

A worktree's PR branch falls behind when the author pushes. `/jam:review` runs `git pull --ff-only` before a round. After a rebase or a force push, the pull fails and the review blocks. Its blocked reason tells the user to run `gh pr checkout {pr} --force`, which resets without checking for local commits.

Jam Board should bring the branch to the PR head with one key or one click. It fast-forwards after a plain push and resets after a rebase or a force push. It refuses when it would lose work. Spec 05 will call the same function before each review round.

## Change

### The function

A new module, `app/core/src/server/refresh.rs`, holds the branch refresh. It runs git and gh through `prs::Runner`, so tests can stub it.

It exposes one function, which the route below wraps and spec 05 will call:

```rust
pub fn refresh_branch(worktree: &Path, branch: &str, pr: u64, runner: &dyn Runner) -> Result<Refreshed, Failure>
```

- `Refreshed` holds the outcome, `current`, `fast-forward` or `reset`, and the new head, the full sha P.
- `Failure` holds an HTTP status, 409 or 500, and a plain-text message.

The function holds one server-wide lock for the whole call. Two refreshes never run at the same time.

It runs these steps in the worktree folder. Every step that fails stops the call. Only steps 6 and 7 move the branch.

1. If `git status --porcelain` prints anything, it fails with 409: `The worktree has uncommitted changes:`, a line break, then the printed lines.
2. It runs `gh pr view {pr} --json state,headRefName,headRepositoryOwner,isCrossRepository`.
   - When gh fails, it fails with 500 and gh's error.
   - When `state` is not `OPEN`, it fails with 409: `PR #{pr} is {state}`.
   - When `branch` is not the PR's local branch, it fails with 409: `{branch} is not the branch of PR #{pr}`. The local branch is the one `Head::local_branch` in `prs.rs` gives: `{owner}/{headRefName}` for a cross-repo PR, else `headRefName`. `Head` and `local_branch` become `pub(super)`.
3. It runs `git fetch {remote} refs/pull/{pr}/head`. The remote is `upstream` when `git remote` lists it, otherwise `origin`. When the fetch fails, it fails with 500 and git's error.
4. P is the sha `git rev-parse FETCH_HEAD` prints. L is the sha `git rev-parse HEAD` prints.
5. When L equals P, it returns `current`.
6. When `git merge-base --is-ancestor L P` succeeds, it runs `git merge --ff-only P` and returns `fast-forward`. When the merge-base command fails, L is not an ancestor.
7. Otherwise it runs `gh api repos/{owner}/{repo}/commits/{L}`. `gh` fills `{owner}` and `{repo}` from the worktree's repository.
   - When gh succeeds, GitHub has L. The author rebased or force-pushed. It runs `git reset --hard P` and returns `reset`.
   - When gh fails, it fails with 409: `{branch} has commits GitHub does not have. A reset would lose them.`, a line break, then gh's error.
8. When the merge or the reset fails, it fails with 500 and git's error.

The fetch uses `GitMode::NoHooks`. Every other git call is local and uses `GitMode::Safe`.

### The route

`api::post` routes `POST /api/worktrees/refresh?path={worktree}&number={pr}` to `refresh.rs`. The arm comes before the generic `["", "api", "worktrees", ..]` arm.

1. A request from another origin gets 403 (`same_origin`).
2. A missing path, a number that is not a positive integer, or a path that is not a linked worktree of a configured main checkout gets 404. The route finds the worktree with `worktrees::linked_worktree`, which becomes `pub(super)`.
3. A worktree with no branch gets 409: `The worktree has no branch`.
4. The route calls `refresh_branch` with the worktree's path and branch.
5. On success, it replies 200 with `{ "outcome": "current" | "fast-forward" | "reset", "head": P }`.
6. On a failure, it replies with the failure's status and message as plain text.

### The board

#### Where it is available

The button and the key exist only where Review exists: on a linked worktree whose branch has an open PR (`hasOpenPr`). The main checkout never gets them. A linked worktree with no open PR gets neither, and the key does nothing there.

#### The button

- The worktree card's PR row (`worktreePrHtml`) gets a button right after Review: `[REVIEW_ACTION, REFRESH_BRANCH_ACTION, ...worktreeActions()]`.
- Its title is `Refresh the branch to the PR head (u)`.
- Its icon is new: an arrow pointing down onto a line, in the board's 16×16 stroke style. The `refresh` icon of "Refresh PR" stays as it is.

#### The `u` key

- `u` on the worktree page does what the button does. This covers the Terminal item, the GitHub item and each session item, as `r` does (`worktreeKey` and `sessionKey`).
- The board stays on the shown bar item. It asks nothing first: no `confirmDiscard`, since the refresh never touches session files.

#### What a refresh does

1. The board posts to `/api/worktrees/refresh?path={worktree}&number={pr}`. It takes the PR number from `worktreePr`.
2. Until the reply comes, a turning icon titled `Refreshing the branch` replaces the button, as `REFRESH_SPINNER` does on a repo tile. Another click or `u` on that worktree does nothing meanwhile.
3. On 200, the button comes back. The board shows nothing else.
4. On any other reply, the button comes back and the board shows `Could not refresh {branch}: {reply text}` in the modal (`tell`).

#### Help

The shortcuts help lists `u`, "Refresh the branch to the PR head", in the **Worktree page** and **Session item** sections.

### `/jam:review`

In `claude-plugin/skills/review/SKILL.md`:

- **Verify** step 2 keeps `git pull --ff-only`. Its two blocked reasons become:
  - `git pull failed: refresh the branch on Jam Board (u on the worktree page)`
  - `HEAD is not the PR head: refresh the branch on Jam Board (u on the worktree page)`
- **Checks** step 5: "`git pull --ff-only` brings in the PR's new commits" becomes "refreshing the branch on Jam Board (`u` on the worktree page) brings in the PR's new commits".

`codex-plugin`, `gemini-plugin` and `antigravity-plugin` each hold a `skills/review/SKILL.md` with the same lines. They get the same edits.

### Docs

- `README.md`, after the paragraph on starting a review: a paragraph on the branch refresh. It says to press `u` on the worktree page, or click the button on its card, and that it needs an open PR. It names the three outcomes and the refusals: uncommitted changes, a branch that is not the PR's, a PR that is not open, and commits GitHub does not have.
- `GLOSSARY.md`, **Jam Board** section, after **Submit**: **Branch refresh**: The Jam Board action that brings a worktree's PR branch to the PR head. It fast-forwards the branch, or resets it after a rebase or a force push. It refuses when it would lose uncommitted changes or local commits.

## How to check

- `just test` and `just check` in `app/` pass.
- Rust tests in `refresh.rs`, with a stub runner:
  - L equals P: `current`, and no merge or reset runs.
  - L is an ancestor of P: `git merge --ff-only P` runs, and the outcome is `fast-forward`.
  - L is not an ancestor and `gh api …/commits/{L}` succeeds: `git reset --hard P` runs, and the outcome is `reset`.
  - L is not an ancestor and `gh api` fails: 409 with the local-commits message and gh's error. No reset runs.
  - Uncommitted changes: 409 with the file list. No fetch runs.
  - A PR that is not `OPEN`: 409. No fetch runs.
  - A branch that is not the PR's local branch, for a same-repo and a cross-repo PR: 409. No fetch runs.
  - The fetch runs `fetch upstream refs/pull/{pr}/head` when `upstream` exists, else `fetch origin …`.
  - A failed `gh pr view`, fetch, merge or reset: 500 with the error.
- Rust tests of the route:
  - A foreign origin is 403.
  - A missing path, a bad number or an unknown worktree is 404.
  - A worktree with no branch is 409.
  - A success replies 200 with `outcome` and `head`.
- Dashboard tests:
  - The card shows the button right after Review only with an open PR. The main checkout and a worktree without an open PR have no button.
  - A click sends `POST /api/worktrees/refresh?path=…&number={pr}`.
  - `u` on the worktree page and on a session item sends the same request while the PR is open, and nothing otherwise.
  - The spinner shows until the reply comes. A second press meanwhile sends nothing.
  - A 200 shows no modal. A 409 shows `Could not refresh {branch}: {text}`.
  - The shortcuts dialog lists `u` in both sections.

## Assumptions

- The refresh fetches `refs/pull/{pr}/head` from the base remote, not the head branch. The ref works for same-repo and cross-repo PRs alike, with no fork remote.
- "Local commits" means commits GitHub does not have. GitHub keeps the commits a force push replaced, and a commit object brings its ancestors, so checking L is enough. When GitHub no longer has an old head, the refresh refuses. A false refusal loses nothing.
- `gh api repos/{owner}/{repo}/commits/{sha}` finds a commit that lives only in the PR's fork, since a fork network shares its commits. The implementer checks this by hand on a cross-repo PR.
- A network or auth failure of `gh api` counts as a refusal. The message carries gh's error, so the user sees the cause.
- No confirmation before a reset. The refusals guarantee nothing is lost.
- The PR card shows GitHub data only, so a refresh changes nothing on it. The board reloads nothing after a refresh.
- The lock lives inside `refresh_branch`, so the route and spec 05 share it.
- The refresh does not check whether a review runs in a tab of the worktree. The user, or spec 05, starts the round after the refresh.
