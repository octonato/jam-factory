# Verify: octonato/remove-desktop-app vs main

- target: octonato/remove-desktop-app vs main (521d8f6..24c30e7)
- repo: /Users/renato/Sources/octonato/jam-factory/remove-desktop-app
- branch: octonato/remove-desktop-app
- head: 24c30e7
- pr: none
- run: factory:octonato/jam-factory/remove-desktop-app/session-20261216-1847-3a7e2af/round-1/

## Reviewers

- jam:independent-reviewer: 3176 + 21458 changed lines (300 or more)
- jam:requirements-reviewer: 3176 + 21458 changed lines (300 or more)

## Findings

### F1: The page's pop-up keys are keys the browser keeps for itself
- severity: **should-fix**
- location: app/core/dashboard/dashboard.html:1215
- source: **requirements-reviewer, independent-reviewer (as a question)**

The change makes a browser tab the only client of the page. Chrome reserves ⇧⌘W (close window) and ⇧⌘[ / ⇧⌘] (previous and next tab), so these keys never reach the page. Yet `JUMP_SHIFT_KEYS`, the shortcut rows at dashboard.html:1223 and dashboard.html:1231, README.md:207 and GLOSSARY.md:80 all tell page users to press them.

**Evidence:** Before the change, the Go menu of the deleted app/src-tauri/src/menu.rs bound `Shift+CmdOrCtrl+W` and caught the key before the page. That menu is gone. Open `http://127.0.0.1:8731/dashboard.html` in Chrome on macOS and press ⇧⌘W, as the `?` dialog says. Chrome closes the whole window with all its tabs. Inside the pop-up, ⇧⌘[ / ⇧⌘] switch browser tabs, not pop-up tabs. Chromium's `IsReservedCommandOrKey` lists `IDC_CLOSE_WINDOW`, `IDC_SELECT_NEXT_TAB` and `IDC_SELECT_PREVIOUS_TAB`. Neither reviewer could run a browser on the Linux host.

**Suggested fix:** Pick keys that browsers do not reserve for the Worktrees tab and the tab steps. Update `JUMP_SHIFT_KEYS`, the tab-step keys, `SHORTCUTS`, README.md:207 and the GLOSSARY "Jump pop-up" entry to match.

### F2: The worktree GitHub link opens a GitHub 404 when the branch has no open PR
- severity: **should-fix**
- location: app/core/dashboard/dashboard.html:2029
- source: **requirements-reviewer, independent-reviewer (as a question)**

`worktreeGithubUrl` links to the open PR, else to `https://github.com/{owner}/{repo}/tree/{branch}`. That branch page does not exist for a local-only branch, for a merged PR whose remote branch GitHub deleted, or for a closed fork PR. The deleted `/api/github` (app/core/src/server/github.rs) fell back to the PR note, the branch's PR in any state, the issue note, then the repo. All of those are real pages.

**Evidence:** Create a worktree with the TUI's `t`. `POST /api/worktrees` runs `git worktree add -b {branch} … HEAD` (app/core/src/server/worktrees.rs:320), so the branch exists only locally. The PR list has no open PR for it, so the worktree card links to `/tree/{branch}`, and GitHub answers 404. Before the change, `gh pr view` failed, no issue note existed, and `gh repo view` gave the repo URL.

**Suggested fix:** Drop the branch step and link to the open PR, else the repo. Or use the branch page only when the branch is known to exist on GitHub.

### F3: No test pins the sandbox header on session files anymore
- severity: **should-fix**
- location: app/core/src/server/api.rs:142
- source: **requirements-reviewer**

The change deleted `a_session_page_cannot_open_lazygit` and `a_session_page_cannot_open_a_terminal` from app/core/tests/server.rs. They were the only tests that asserted `Content-Security-Policy: sandbox` on `/api/file`. The header keeps a script in a session HTML file from running as the server's origin. Without it, that script passes the same-origin check on `POST /api/worktrees/remove?force=true`, `/api/submit` and `/api/archive`.

**Evidence:** The reviewer removed `.with_header("Content-Security-Policy", "sandbox")` in a scratch copy and ran `cargo test -p jam-board-core --all-targets`. All 257 + 45 + 12 tests passed. A search for `Content-Security-Policy` in `app/` now finds only api.rs:142, with no test.

**Suggested fix:** Assert the header in a file-route test, such as `file_route_serves_content_with_its_type` at server.rs:584.

### F4: `just install` leaves the old Desktop app in /Applications
- severity: **should-fix**
- location: app/justfile:66
- source: **requirements-reviewer**

The change removed the `deploy-board` lines that replaced `/Applications/Jam Board Desktop.app` and deleted the older `/Applications/Jam Board.app`. Nothing removes the installed app now, and the README no longer mentions it. Existing users keep a stale app that still claims `jam-board://`.

**Evidence:** A user who installed before this change runs `just install`. `deploy-board` only touches `~/.local/bin`, so `/Applications/Jam Board Desktop.app` stays. If launched, it loads the new dashboard.html from the server. Its Go menu, which takes ⇧⌘B, ⇧⌘W, ⌘G, ⌘T and the other board keys before the page, evals `onMenuShortcut` (deleted app/src-tauri/src/windows.rs:56). The new page has no such function, so every one of those keys does nothing. The same recipe already deletes the old `jam-board-tui` binary at justfile:67.

**Suggested fix:** Add `rm -rf "/Applications/Jam Board Desktop.app"` and `rm -rf "/Applications/Jam Board.app"` next to the `jam-board-tui` cleanup.

### F5: ⌘o fails on a checked-out PR from a fork
- severity: **should-fix**
- location: app/tui/src/app.rs:1006
- source: **independent-reviewer, requirements-reviewer**

`pr_action` now always passes the row's local branch to `gh pr view {branch} --repo {github} --web` (app/tui/src/actions.rs:178). For a cross-repo PR, the server names the local branch `{owner}/{headRefName}` (app/core/src/server/prs.rs:316). GitHub knows the PR by its head branch `headRefName`, so `gh` finds no PR for the local name.

**Evidence:** PR #12 comes from bob's fork, on the head branch `patch-1`. Check it out with `c`. The checkout creates the local branch `bob/patch-1` (prs.rs:624, pinned by `checkout_of_a_cross_repo_pr_passes_its_local_branch`). The TUI matches the row to PR #12 (app/tui/src/board.rs:298). ⌘o now runs `gh pr view bob/patch-1 --repo o/r --web`. `gh` fails with `no pull requests found for branch "bob/patch-1"`, and the TUI shows that as the notice. Before the change, ⌘o opened `https://github.com/o/r/pull/12` from `row.pr`. No test has a row whose local branch differs from the PR head: the test at app.rs:2181 uses branch `b` for PR #7. Neither reviewer ran `gh` against GitHub.

**Suggested fix:** Run `gh pr view --web` with no branch argument, with the worktree as the working folder. `gh` then finds the PR from the branch config that `gh pr checkout` set, in any state. At least, open `repo.pr_url(pr.number)` when `row.pr` is set, and call `gh` only otherwise.

### F7: The store module doc still lists the GitHub sign-in hosts
- severity: **nit**
- location: app/store/src/root.rs:15
- source: **independent-reviewer, requirements-reviewer**

The change edited this line and deleted `resolve_sign_in_hosts`, but the module doc still says the module finds "the GitHub sign-in hosts". No function in the module reads `githubSignInHosts` now.

**Suggested fix:** Remove "the GitHub sign-in hosts" from the list.

## Dropped

- F6: The new `jb` test reads `JAM_FACTORY_PORT` from the environment (app/jb/src/main.rs:206): fails rule 3: the TUI test `a_config_with_github_user_gives_the_port_and_user` (app/tui/src/main.rs:77) also reaches `resolve_port` and reads the same variable. The root.rs tests that pass the variable call the private `resolve_port_with`, which the `jb` crate cannot reach.

## Open questions

- Q1 (F2): Where should the page's GitHub link go? Apart from the 404 cases, the new link changes two more cases. An issue worktree now opens the branch, not the issue. A worktree whose PR is merged or closed no longer opens that PR. Also, `o` on a session in a main checkout used to post `/api/open/github/...` and now does nothing (test `o does nothing on a session item without a listed worktree`). The TUI's ⌘o moved to the branch's PR in any state, while the page moved to open PRs only. Is that split intended?
- Q2 (F1): Does ⇧⌘W reach the page in your browser? Neither reviewer could run a browser on the Linux host.
- Q3: Should the citation links still open editors? A click on a `path:line` citation opens Zed, and a ⌘-click opens IntelliJ, in session files and lessons (dashboard.html:2979, dashboard.html:4187). README.md:593 documents this. The requirement lists "editor launchers" among what leaves the page. The session route `POST /api/open/<tool>/<org>/<repo>/<branch>/<id>` now exists only for these links. Remove them so the page is purely a reader, or keep the one-click jump from a review finding to the code?
- Q4: Should the server still write `.nogit/pr.md` and `.nogit/issue.md`? Checkout and issue worktree creation still write them (prs.rs:672, worktrees.rs:270). Their only reader, `/api/github`, is gone, and the README no longer mentions them. Keep them as notes for you or for agents, or drop them?
- Q5 (F5): ⌘o on a detached-HEAD row passes the commit to `gh` as a branch name, and the TUI shows the `gh` error as the notice. Before the change, it showed "{branch} has no open PR". Is the `gh` error notice acceptable there?
- Q6: Each `o` in the TUI and each `jb` run opens a new browser tab, not the tab that already shows the page. Is that acceptable?
