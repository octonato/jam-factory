**NEEDS WORK**

I found five should-fix problems and one nit. One is a requirement miss in the terminal UI. The page also keeps shortcuts that the browser takes for itself. Rust fmt, clippy and the Rust tests pass. One TUI test fails, but only because of where my copy sat. I could not run the dashboard Node tests: this host has no `node` (or `just`).

## Findings

### 1. should-fix: `⌘o` fails on checked-out PRs from forks
- **Where:** `app/tui/src/actions.rs:178` (178-185), and the caller `app/tui/src/app.rs:1006`.
- **Who it hits:** anyone reviewing a fork PR in the TUI. The requirement says `⌘o` opens the branch's PR in any state.
- **What happens:**
  - The server names the local branch of a cross-repo PR `{owner}/{headRefName}`. See `app/core/src/server/prs.rs:316` and the test `a_cross_repo_pr_branch_has_the_owner`, which gives `bob/patch-1`.
  - The TUI's `c` checks the PR out on that branch.
  - `⌘o` then runs `gh pr view bob/patch-1 --repo o/r --web`.
  - `gh` matches a PR by its head label. For a fork PR the label is `bob:patch-1`, not `bob/patch-1`.
  - So `gh` replies `no pull requests found for branch "bob/patch-1"`, and the TUI shows that as the notice.
- **Before the change:** `⌘o` used `row.pr`, which matches `pr.branch == row.branch`, and opened `https://github.com/o/r/pull/1`.
- **Why tests miss it:** `branch_pr_opens_the_pr_of_the_branch_with_gh` uses exactly this branch shape, `alice/feat`, against a stub `gh`.
- **Evidence:** I traced the code; I could not run `gh` against GitHub here.
- **Fix, either of:**
  - Run `gh pr view --web` with no branch argument, with the worktree as the working folder. `gh` then finds the PR from the branch's git config (`gh pr checkout` sets `refs/pull/N/head`), in any state.
  - At least open `repo.pr_url(pr.number)` when `row.pr` is set, and fall back to `gh` only otherwise.

### 2. should-fix: the documented pop-up keys are browser keys
- **Where:**
  - `app/core/dashboard/dashboard.html:1215` (`JUMP_SHIFT_KEYS`)
  - the shortcut rows at `dashboard.html:1223` and `dashboard.html:1231`
  - `README.md:207` ("The ⇧⌘B and ⇧⌘W pop-up of the Jam Board page …")
  - `GLOSSARY.md:80` ("Jump pop-up")
- **What happens:**
  - The change makes a normal browser tab the only place the page runs, and rewrites the README and GLOSSARY lines to point these keys at the browser page.
  - Chrome reserves ⇧⌘W (close window) and ⇧⌘[ / ⇧⌘] (previous/next tab). Chromium's `IsReservedCommandOrKey` lists `IDC_CLOSE_WINDOW`, `IDC_SELECT_NEXT_TAB` and `IDC_SELECT_PREVIOUS_TAB`. These keys never reach the page.
- **Scenario:** open `http://127.0.0.1:8731/dashboard.html` in Chrome on macOS. Press ⇧⌘W, as the `?` dialog says. The whole Chrome window closes with all its tabs. Inside the pop-up, ⇧⌘[ / ⇧⌘] switch browser tabs instead of pop-up tabs.
- **Evidence:** Chromium's reserved-command list. I could not run a browser here.
- **Fix:** pick keys the browser does not reserve. Then update `SHORTCUTS`, README:207 and the GLOSSARY entry.

### 3. should-fix: the change drops the only test of the sandbox header on session files
- **Where:** the header is set at `app/core/src/server/api.rs:142`. The deleted tests were `a_session_page_cannot_open_lazygit` and `a_session_page_cannot_open_a_terminal` in `app/core/tests/server.rs`.
- **Why it matters:** session HTML is served from the same origin as the page. Without the `Content-Security-Policy: sandbox` header, a script in a session HTML file runs as `http://127.0.0.1:{port}`. It passes the same-origin check on `POST /api/worktrees/remove?force=true`, `/api/submit` and `/api/archive`. The header is the guard.
- **Evidence:** I removed `.with_header("Content-Security-Policy", "sandbox")` in a scratch copy and ran `cargo test -p jam-board-core --all-targets`. Result: 257 + 45 + 12 passed. The mutation is not caught.
- **Fix:** assert the header in a file-route test, e.g. `file_route_serves_content_with_its_type` at `app/core/tests/server.rs:584`.

### 4. should-fix: the worktree GitHub link often opens a GitHub 404
- **Where:** `worktreeGithubUrl` at `app/core/dashboard/dashboard.html:2029` (2029-2035).
- **What happens:** without an open PR, the link goes to `https://github.com/{owner}/{repo}/tree/{branch}`. That page is a 404 in the common cases:
  - A fresh worktree from the TUI's `t`. `POST /api/worktrees` runs `git worktree add -b {branch} … HEAD` (`app/core/src/server/worktrees.rs:320`). The branch is local only until pushed.
  - A merged PR whose remote branch GitHub deleted.
  - A closed fork PR.
- **Before the change:** `/api/github` gave the PR note, then the branch's PR in any state, then the issue note, then the repo. All of those are real pages.
- **Fix:** drop the branch step (open PR, else repo), or only use the branch page when the branch is known to be on GitHub.

### 5. should-fix: `just install` leaves the old Desktop app installed
- **Where:** `deploy-board` in `app/justfile:67`.
- **What happens:** the change removed the step that replaced `/Applications/Jam Board Desktop.app`, and nothing deletes it now. Existing users keep a stale app in /Applications that still claims `jam-board://`. If launched, its terminals and buttons call endpoints that now return 404. The same recipe already removes old installs (`jam-board-tui`, and before this change `Jam Board.app`).
- **Fix:** add `rm -rf "/Applications/Jam Board Desktop.app"` next to the `jam-board-tui` cleanup.

### 6. nit: stale module comment
`app/store/src/root.rs:15` still lists "the GitHub sign-in hosts". The change deleted `resolve_sign_in_hosts`.

## Questions
- **Citation links still open editors.** A click on a `path:line` citation opens Zed (⌘-click: IntelliJ), in session files and lessons (`dashboard.html:2971`, `dashboard.html:4187`). The requirement lists "editor launchers" among what leaves the page. The change keeps these links and documents them at `README.md:593`. The session route `POST /api/open/<tool>/<org>/<repo>/<branch>/<id>` now exists only for them.
  - Remove them: the page is purely a reader, and that route goes too.
  - Keep them: you keep the one-click jump from a review finding to the code.
- **Notes nothing reads.** `.nogit/pr.md` and `.nogit/issue.md` are still written on checkout and on issue worktree creation (`prs.rs:672`, `worktrees.rs:270`). Their only reader, `/api/github`, is gone, and the README no longer mentions them. Keep them as notes for you or for agents, or drop them as code that only served a removed feature?

## Set aside
- The `jb` test `the_worktree_page_uses_the_configured_repos_and_port` fails when `JAM_FACTORY_PORT` is set (I confirmed it). Rule 3: the TUI's `a_config_with_github_user_gives_the_port_and_user` has the same env dependence.
- `⌘o` on a detached-HEAD row passes the short sha as a branch: rare, and it just ends in a `gh` error notice.
- Cross-site POSTs from other websites to the server: pre-existing, and the same-origin checks did not change.
- Each `o` / `jb` opens a new browser tab instead of reusing one: comes with using `open URL`, not a defect.
- `readTabSizes` keeps its old name but now reads only the viewer zoom: cosmetic.
- `jb` and the TUI each build the same page URL: a design preference, no failure.

## Verification
- **Reviewed:** commit 24c30e7, range 521d8f6..HEAD. I ran everything in a scratch worktree, now removed; the user's worktree is unchanged.
- `cargo +1.95.0 fmt --all -- --check`: pass.
- `cargo +1.95.0 clippy --all-targets --locked -- -D warnings`: pass.
- `cargo +1.95.0 test --locked --all-targets --no-fail-fast`: every test binary passes except one test.
  - `poll::tests::a_poll_sends_the_agent_states` (330 of 331 pass in `jam-board`) fails.
  - It fails because my scratch worktree was under `/tmp/`, which the TUI filters out as a temp folder (`TEMP_FOLDERS`). The change does not touch it.
- **Mutation:** removing the CSP sandbox header leaves all core tests green (finding 3).
- **Not run:** `node --test core/dashboard/dashboard.test.cjs`, because `node` is missing here. `just` is missing too, so I ran its steps one by one.
