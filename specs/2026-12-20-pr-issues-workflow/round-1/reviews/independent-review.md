NEEDS WORK

## Findings

### 1. should-fix: take's Done drafts a new PR for branches that already have one

- **Location**: `claude-plugin/skills/take/SKILL.md:230 (230-237)`. The same section appears in `codex-plugin/skills/take/SKILL.md`, `gemini-plugin/skills/take/SKILL.md` and `antigravity-plugin/skills/take/SKILL.md`.
- **Rationale**: take's **Done** is shared with other flows, and it now drafts `pr.md` and prints a new-PR link without checking the session's flow or whether the branch already has an open PR. Three other flows end in it:
  - `/jam:feedback` (`claude-plugin/skills/feedback/SKILL.md:72`). This flow only runs on a branch with an open PR.
  - `/jam:review --fix` on a build or vibe session (`claude-plugin/skills/review/SKILL.md:77`).
  - A review session's `--fix` (`SKILL.md:189`). Its PR is a coworker's PR, and **Checks** step 3 requires it to be `OPEN`.
- **Evidence** (scenario):
  1. Take a branch `octonato/x` with open PR #42 and a done build session.
  2. Run `/jam:feedback`. Triage returns `finalize`, so the flow goes to take's **Done**.
  3. `repo_config` returns `prEnabled` absent, so Done writes `pr.md`.
  4. The terminal shows "the PR title, the description and the PR link" for `compare/main...octonato%2Fx`. That is a new-PR form for a branch that already has PR #42.
  5. Run `/jam:review --fix` in a review session instead. Done drafts a PR for the coworker's branch into the review session and prints the same kind of link.

  Jam Board hides the button in both cases, because of the open PR and the `review` flow. Only the terminal gets it wrong.

### 2. should-fix: finalize loses the deferral reasons when the walk stops on a `Fix`

- **Location**: `claude-plugin/skills/finalize-session/SKILL.md:121 (121-124)`, together with `:71` and `:82`. The same text appears in the codex, gemini and antigravity copies.
- **Rationale**: the skill tracks "the walk covered at least one entry" only within the current run, and it saves the reasons nowhere. `Keep` only adds `- reviewed: yes`. A walk that ends on a `Fix` stops before **Write the journal** and **PR description**.
- **Evidence** (scenario):
  1. `deferred.md` holds E1 and E2.
  2. Run 1: pick `Walk`, `Keep` E1 and `Fix` E2. The run stops at `SKILL.md:82`.
  3. `/jam:resume` runs Implement. With `lastRound: true`, it goes to take's **Done**, which redrafts `pr.md`. That draft lists the deferred entries but gives no reasons.
  4. Run 2: E1 is reviewed, so the walk has "No entry to cover". Step 1 reuses `pr.md`.

  The final PR description never says why E1 was deferred, even though the finalize walk covered it. The request requires that reason.

### 3. should-fix: Open PR comes back after the branch's PR is merged

- **Location**: `app/core/dashboard/dashboard.html:4138 (4138-4144)`. `README.md:481` documents the same rule.
- **Rationale**: `showOpenPr` checks only the list of open PRs. The page already loads the branch's PR in any state into `worktreePrUrl`, and it ignores it here. So a finalized session with `pr.md` offers Open PR again once its PR is merged or closed. That breaks "only when appropriate".
- **Evidence** (probe test, run in a throwaway worktree at `dff72f0`):
  - Setup: a session with `pr.md`. `api/prs` returns `[]`. `api/worktrees/pr` returns `https://github.com/acme/foo/pull/7`.
  - Result: `worktreePrUrl.url` is that PR, and the viewer head still holds `data-action="open-pr"`. The test passed, so the button shows.
  - Impact: for a squash-merged branch, GitHub's compare form still shows the branch's diff and offers Create. One click can open a second PR for work that is already merged.

### 4. nit: GLOSSARY.md has no Open PR entry

- **Location**: `GLOSSARY.md:28`.
- **Rationale**: `AGENTS.md` says a change that adds a Jam Board concept defines it in `GLOSSARY.md`. Its sibling page action, **Submit** (`GLOSSARY.md:72`), has an entry. The message of commit `dff72f0` also says the glossary covers the button.

## Questions

- After a successful post, Submit closes the tab when the server replies 500 "Posted {url}, but could not write submitted.md" (`dashboard.html:3770`). The review is on GitHub and the URL is known. A test covers this on purpose. Is closing the tab the intended behaviour?
- The Open PR link uses the worktree's current branch (`worktree.branch`), not the session's branch. Suppose a worktree switches to another branch. An older session with `pr.md` then offers its old draft for the new branch. Is that intended?
- Nothing limits the length of the prefilled URL. A redraft that adds deferral reasons may exceed what GitHub accepts in a URL. Is that acceptable?

## Verification

- **Target**: branch `octonato/pr-issues-workflow`, commits `2ea74f3..dff72f0`. HEAD is `dff72f0d536e0b25e0ac090c865e156357ba8ec6`.
- **Tests**: run in a throwaway worktree at `dff72f0`.
  - `node --test app/core/dashboard/dashboard.test.cjs`: 285 passed, 0 failed.
  - `cargo +1.95.0 test --locked -p jam-factory-store -p jam-board-core -p jam-factory-mcp`: all passed (store 211, core 264 plus server 39, mcp 75 plus 39). The git-dependent `commit.rs` tests ran and were not skipped.
- **Probe**: the finding 3 probe test was added only in the throwaway worktree. The worktree was then removed, and the checkout is clean.
- **Test integrity**: one existing assertion changed. The shortcuts test no longer expects `a`, and `a` joins the removed-key list. Base commit `2ea74f3` removed the `a` key, so the old expectation was stale. The change is justified.
- **Skills**: reviewed by reading only, not run. The four plugin copies match, apart from tool names and command prefixes.
- **Scope**: every changed file belongs to the task. `repos.rs` follows the sibling `names` and `github_repos` pattern. `commit.rs` skips only the root `pr.md`, and a test covers that.
