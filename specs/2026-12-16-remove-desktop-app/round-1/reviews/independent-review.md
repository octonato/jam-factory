NEEDS WORK

## Findings

1. **should-fix**: `⌘o` breaks on the worktree row of a fork PR. Location: `app/tui/src/app.rs:1006` (`pr_action`) and `app/tui/src/actions.rs:178` (`open_branch_pr`).
   - Why: `⌘o` now always passes the local branch name to `gh pr view`. For a fork PR that Jam Board checked out, the local branch is not the PR's GitHub head, so `gh` finds no PR.
   - Evidence (failing scenario):
     - PR #12 comes from the fork of `bob`, on the head branch `patch-1`.
     - Check it out from the TUI PR pane. `/api/prs/checkout` names the local branch `bob/patch-1` (`app/core/src/server/prs.rs:316` `local_branch()`, pinned by `checkout_of_a_cross_repo_pr_passes_its_local_branch` at `prs.rs:1642`).
     - The TUI matches that row to PR #12 (`app/tui/src/board.rs:298` compares with the listed `branch`, which is also `bob/patch-1`).
     - Before this change, `⌘o` opened `https://github.com/o/r/pull/12` from `row.pr`.
     - Now it runs `gh pr view bob/patch-1 --repo o/r --web`. GitHub knows PR #12 only by the head `patch-1`, so `gh` fails and the TUI shows `no pull requests found for branch "bob/patch-1"`.
   - This hits reviewers, who check out coworkers' PRs. The requirement is to open "the branch's PR", and this is that PR.
   - The changed test at `app.rs:2181` now expects `BranchPr { branch: "b" }` for a row with a known PR #7. No test has a row whose local branch differs from the PR head.

2. **nit**: The new `jb` test reads `JAM_FACTORY_PORT` from the environment. Location: `app/jb/src/main.rs:206`.
   - Why: `worktree_page` calls `resolve_port`, which prefers the env var. So the test fails in any shell that exports the variable.
   - The README this change edits tells users to set `JAM_FACTORY_PORT` to reach a branch server.
   - The sibling tests in `app/store/src/root.rs` pass the variable explicitly (`resolve_port_with(home, None)`).
   - `JAM_FACTORY_PORT=8740 cargo test -p jb` fails on `the_worktree_page_uses_the_configured_repos_and_port`.

3. **nit**: The module doc at `app/store/src/root.rs:15` still lists "the GitHub sign-in hosts". This change deleted `resolve_sign_in_hosts` and edited this same line.

## Questions

- **Where should the page's GitHub link go?** The deleted `/api/github` picked the first match: the PR note, the branch's PR in any state, the issue note, then the repo. The new client-side URL (`dashboard.html:2029` `worktreeGithubUrl`) picks the open PR from the cached list, else `/tree/{branch}`, else the repo. Three cases change:
  - A fresh worktree from `t`, not pushed yet, opens a GitHub 404.
  - A worktree whose PR is merged or closed, and whose remote branch is deleted, opens a 404. It used to open the PR.
  - An issue worktree opens the branch instead of the issue.

  Also, `o` on a session in a main checkout used to post `/api/open/github/...`. It now does nothing (test `o does nothing on a session item without a listed worktree`). The TUI's `⌘o` moved to "any state", while the page moved to "open PRs only". Is that split intended?
- **Does ⇧⌘W reach the page in your browser?** Chrome and Firefox on macOS reserve ⇧⌘W to close the window, and a page cannot override it. The browser is now the only client. Yet the README, the GLOSSARY "Jump pop-up" entry and the shortcuts dialog all point page users to ⇧⌘W. I could not check this here: the host is Linux and has no browser.

## Verification

- Target: branch `octonato/remove-desktop-app` against `main`, commits `521d8f6..24c30e7`. I reviewed HEAD `24c30e7`.
- `just` is not installed on this Linux host. I ran the four commands of `just build` directly in the checkout:
  - `cargo fmt --all -- --check`: pass.
  - `cargo clippy --all-targets --locked -- -D warnings`: pass.
  - `node --test core/dashboard/dashboard.test.cjs`, with Node 26.12.0 from mise: 304 pass, 0 fail.
  - `cargo test --locked --all-targets`: all suites pass (jam-board 331+2+16, core 257 + server 45 + version 12, mcp 75+10+3+25, server startup 7, store 212, jb 4).
- Mutation checks ran in a throwaway worktree at `24c30e7`, which I then removed:
  - I deleted the `state.sessions` filter in `archiveSession` (`dashboard.html:4179`). The test `archiving a session shows its worktree page` caught it.
  - I changed the `o` guard at `app.rs:974` from `modifiers.is_empty()` to `!command`. The test `option_o_and_command_enter_do_nothing_on_a_row` caught it.
  - `JAM_FACTORY_PORT=8740 cargo test -p jb` fails, as finding 2 says.
- Not run:
  - No browser session, because the host is Linux.
  - No `gh` call against GitHub. Finding 1 rests on the checkout's branch naming and on GitHub matching PRs by their head branch name.
  - The macOS `open` paths of `jb` and the TUI.
- Scope: every changed file belongs to the removal. `AGENTS.md` is followed: the GLOSSARY defines the new term "Jam Board page" and drops the entries of removed things.
