# Tasks: session-20261216-1847-3a7e2af

### T1: TUI keys for the browser page and any-state PRs
- source: plan task 1
- status: done
- commit: .@5b3ba99

Files: `app/tui/src/app.rs`, `app/tui/src/actions.rs`, `app/tui/src/help.rs`, and `app/tui/src/client.rs` if needed.

- In `row_action`, `o` with no modifiers gives `Action::Page { worktree }`. `⌥o` and `⌘enter` give no action.
- `⌘o` gives a new action that opens the branch's PR in any state. It carries the branch and the repo's GitHub `owner/name` (the same name `RepoRow::pr_url` uses). The action runs `gh pr view {branch} --repo {owner/name} --web` through the runner. On failure, it shows `gh`'s error as a notice. It no longer needs `row.pr`, so drop the "has no open PR" notice.
- Delete `Action::Board` and `open_board`. Drop the `open_link` import from the TUI if nothing else uses it.
- Help: `o` reads "Open the worktree page in the browser", `⌘o` reads "Open the branch's PR on GitHub". Remove the `⌘enter` entry.
- Tests: update the tests that pressed `o`, `⌥o`, `⌘o` and `⌘enter` on a row. Add tests that `o` gives `Page`, `⌘o` gives the new action for a row without an open PR, `⌥o` and `⌘enter` give `None`, and the new action runs `gh` with exactly `pr view {branch} --repo {owner/name} --web`.

### T2: delete the Tauri app and the `jam-board://` link
- source: plan task 2
- status: done
- commit: .@819ab5c

Files: `app/src-tauri/` (delete), `app/Cargo.toml`, `app/Cargo.lock`, `app/.gitignore`, `app/ui/index.html` (delete if only Tauri uses it), `app/core/src/link.rs`, `app/core/src/lib.rs`, `app/jb/src/main.rs`, `app/justfile`, the root `justfile`, `try-branch`, `app/tui/src/actions.rs` if it still uses the link.

- Remove `src-tauri` from the workspace members and delete the folder. Run `cargo update --workspace` so `Cargo.lock` drops the Tauri crates.
- Delete `core/src/link.rs` and its export, unless `jb` needs a helper from it. `jb` opens `http://127.0.0.1:{port}/dashboard.html#/worktree/{encoded path}` in the default browser with `open`. It keeps its checks that the folder is a linked worktree of a checkout in `repos`. It reads the port the way the TUI does (`JAM_FACTORY_PORT`, then config, then 8731). Update its tests.
- `app/justfile`: drop `signing_identity`, `create-signing-cert`, the Tauri build and `/Applications` copy in `deploy-board`, and the `run` recipe that runs `jam-board-desktop`. `deploy-board` keeps installing `jb` and `jam-board`. Drop `cargo tauri` checks from `release`. Fix every recipe comment that names Jam Board Desktop.
- Root `justfile`: fix its recipe comments the same way.
- `try-branch`: build and start only the branch's `jam-factory-server` (and its MCP port), print the page URL `http://127.0.0.1:{port}/dashboard.html`, and keep the server in the foreground until Ctrl+C.
- Remove the Tauri CLI from the repo's `mise` config if it is there.

### T3: remove the terminal
- source: plan task 3
- status: done
- commit: .@462b7ee

Files: `app/core/src/server/{mod.rs,pty.rs,terminal.rs,terminals.rs,api.rs,open.rs}`, `app/core/tests/server.rs`, `app/core/Cargo.toml`, `app/core/dashboard/{dashboard.html,dashboard.test.cjs,xterm.js,xterm.css,addon-fit.js}`, `app/core/src/server/dashboard.rs`.

- Server: delete `pty.rs`, `terminal.rs` and `terminals.rs`. Remove `Terminals` from `Server`, `Shared`, `handle` and `api`. Remove the WebSocket upgrade branch in `serve`. Remove every `/api` endpoint that only terminals use, and the `terminalWrapper` config reading (an unknown `terminalWrapper` key in `config.json` stays harmless). Drop the Cargo dependencies only these modules used.
- Remove the lazygit and iTerm open tools if only the page and terminals used them. Keep the `zed` and `intellij` open tools: the TUI and lesson citations call them.
- Page: delete the Terminal item, the terminal tabs, the term store, the terminal marks and counts on the home page and the PRs page, the terminal font setting, the Terminals tab of the jump pop-up, and every key that opens or selects a terminal. Delete the xterm assets and their `<script>`/`<link>` tags and their embedded entries in `dashboard.rs`.
- A worktree page with no session shows the worktree card and a short "no sessions" line.
- Update the dashboard Node tests and the Rust server tests.

### T4: strip the page buttons and the Desktop-only code
- source: plan task 4
- status: done
- commit: .@d0a2acf

Files: `app/core/dashboard/dashboard.html`, `app/core/dashboard/dashboard.test.cjs`, `app/core/src/server/*` for endpoints that become unused, `app/core/tests/server.rs`.

- Remove everything behind `window.__TAURI__`: the GitHub item and GitHub view, new windows, ⌘-click to open a window, standalone windows (`?standalone`), `openMainWindow`, the Go menu keys and the GitHub zoom setting.
- Keep only these buttons: the GitHub link (opens in a new tab with `target="_blank" rel="noopener"`), Archive with its Commit and archive dialog, and Submit. Remove lazygit, iTerm, Zed, IntelliJ, Review, Refresh branch, Refresh PR, Check out, New worktree (`+`, `b`), the new-window icon and the dismiss bell, with their handlers and keys (`g`, `e`, `i`, `t`, `r`, `u`, `c`, `b`, `d`, `x`, ⌘T, ⌘G, ⌘N, ⌘0, ⇧⌘G). Remove Delete worktree and the Start work on issue pop-up. Update the `?` shortcuts list.
- Keep the home page, the PRs page, the PR page, the worktree page, the font buttons, navigation keys, `?`, `a`, `s`, ⇧⌘B and ⇧⌘W.
- Server: delete endpoints and modules only the removed buttons used, such as the branch refresh. Before removing an endpoint, check `app/tui/src/client.rs`: keep every endpoint the TUI calls.
- Update the Node tests and the Rust tests.

### T5: docs
- source: plan task 5
- status: done
- commit: .@24c30e7

Files: `README.md`, `GLOSSARY.md`.

- README: describe the Jam Board page in the browser instead of Jam Board Desktop. Remove the sections on the Desktop App, signing, the terminal, `terminalWrapper`, `githubSignInHosts`, the GitHub tab, the Go menu, new windows, review/refresh/delete/new-worktree from the page and `jb`'s window. Document the TUI's `o` and `⌘o`, the new `jb` and the new `try-branch`. Keep Archive, Commit and archive, and Submit, now on the page.
- GLOSSARY: rename the **Jam Board Desktop** section and entry to the Jam Board page served by `jam-factory-server` and opened in a browser. Delete the entries of removed things: Terminal mark, Terminal item, Terminal wrapper, Branch refresh, GitHub view, the removed Go menu keys and the Terminals tab of the jump pop-up. Update **Main checkout**, **Session**, **Archived session**, **Submit**, **Reviewed chip** and **Bar** to name the page.
- Leave `specs/` untouched: it is release history.

### T6: The page's pop-up keys are keys the browser keeps for itself
- source: round 1 F1
- status: done
- commit: .@eacfe2f

Problem: the browser tab is now the only client of the page. Chrome reserves ⇧⌘W (close window) and ⇧⌘[ / ⇧⌘] (previous and next tab), so these keys never reach the page. Yet `JUMP_SHIFT_KEYS`, the shortcut rows and the docs tell page users to press them.

Location: `app/core/dashboard/dashboard.html:1215` (`JUMP_SHIFT_KEYS`), the shortcut rows at `dashboard.html:1223` and `dashboard.html:1231`, `README.md:207`, `GLOSSARY.md:80` ("Jump pop-up").

Suggested fix: pick keys that browsers do not reserve for the Worktrees tab and the pop-up tab steps. Update `JUMP_SHIFT_KEYS`, the tab-step keys, `SHORTCUTS`, the README line and the GLOSSARY "Jump pop-up" entry to match. Update the dashboard Node tests.

### T7: The worktree GitHub link opens a GitHub 404 when the branch has no open PR
- source: round 1 F2
- status: done
- commit: .@5449d23

Problem: `worktreeGithubUrl` links to the open PR, else to `https://github.com/{owner}/{repo}/tree/{branch}`. That branch page does not exist for a local-only branch (a fresh worktree from the TUI's `t`), for a merged PR whose remote branch GitHub deleted, or for a closed fork PR.

Location: `app/core/dashboard/dashboard.html:2029` (`worktreeGithubUrl`).

Suggested fix: drop the branch step and link to the open PR, else the repo. Update the function's comment and the dashboard Node tests.

### T8: No test pins the sandbox header on session files anymore
- source: round 1 F3
- status: done
- commit: .@487e75a

Problem: the change deleted the only tests that asserted `Content-Security-Policy: sandbox` on `/api/file`. The header keeps a script in a session HTML file from running as the server's origin. Removing it leaves every core test green.

Location: `app/core/src/server/api.rs:142`.

Suggested fix: assert the header in a file-route test, such as `file_route_serves_content_with_its_type` in `app/core/tests/server.rs`.

### T9: `just install` leaves the old Desktop app in /Applications
- source: round 1 F4
- status: done
- commit: .@b00e5a7

Problem: `deploy-board` no longer replaces or deletes `/Applications/Jam Board Desktop.app` or the older `/Applications/Jam Board.app`. Existing users keep a stale app that still claims `jam-board://` and whose menu keys do nothing on the new page.

Location: `app/justfile:66` (`deploy-board`).

Suggested fix: add `rm -rf "/Applications/Jam Board Desktop.app"` and `rm -rf "/Applications/Jam Board.app"` next to the `jam-board-tui` cleanup.

### T10: ⌘o fails on a checked-out PR from a fork
- source: round 1 F5
- status: done
- commit: .@e57d8bb

Problem: `pr_action` always passes the row's local branch to `gh pr view {branch} --repo {github} --web`. For a cross-repo PR, the server names the local branch `{owner}/{headRefName}` (`app/core/src/server/prs.rs:316`). GitHub knows the PR by its head branch, so `gh` fails with `no pull requests found for branch "bob/patch-1"`. Before the change, ⌘o opened the PR from `row.pr`.

Location: `app/tui/src/app.rs:1006` (`pr_action`), `app/tui/src/actions.rs:178` (`open_branch_pr`).

Suggested fix: run `gh pr view --web` with no branch argument, with the worktree as the working folder, so `gh` finds the PR from the branch config that `gh pr checkout` set, in any state. At least, open `repo.pr_url(pr.number)` when `row.pr` is set, and call `gh` only otherwise. Add a test with a row whose local branch differs from the PR head.

### T11: Remove the leftovers of the obsolete config keys
- source: deferred E1
- status: done
- commit: .@76ea561

`githubSignInHosts` and `terminalWrapper` are obsolete. No code reads them now.

- Remove "the GitHub sign-in hosts" from the module doc at `app/store/src/root.rs:15`.
- Delete the tests that only check that these keys do not break config parsing: `bad_terminal_wrapper_does_not_break_port` and `bad_sign_in_hosts_do_not_break_port` in `app/store/src/root.rs`, and `config_repos_ignore_a_terminal_wrapper` in `app/core/src/server/repos.rs`.
- Search `app/`, `README.md`, `GLOSSARY.md` and `try-branch` for any other code or text that still reads or names these keys, and remove it. Leave `specs/` untouched.

### T12: The page's GitHub link opens the branch's PR in any state
- source: deferred E2
- status: done
- commit: .@dd4649f

The GitHub link on the worktree card (`worktreeGithubUrl` in `app/core/dashboard/dashboard.html`) opens the branch's open PR, else the repo page. It must open the branch's PR whether it is open, closed or merged, and the repo page only when the branch has no PR. This is the same rule as ⌘o in the TUI, which runs `gh pr view --web` in the worktree.

The page's cached PR list holds only open PRs. Find the PR in any state the cheapest way that works for a fork checkout too (local branch `{owner}/{headRefName}`), for example a small server endpoint that runs `gh pr view --json url` in the worktree and the page links to its answer, falling back to the repo page. Update the dashboard Node tests and the Rust tests. Update `README.md` if it describes the link.

### T13: Remove the jump pop-up from the page
- source: deferred E3
- status: done
- commit: .@e1f8e64

The jump pop-up (Branches and Worktrees tabs) only made sense in the Desktop app. Remove it completely from `app/core/dashboard/dashboard.html`: its markup, styles, state, render code, `JUMP_TABS`, `JUMP_SHIFT_KEYS`, every key that opens it or steps its tabs (⇧⌘B, ⇧⌘E, and the pop-up use of ⌥⌘[ / ⌥⌘]), and its rows in `SHORTCUTS`. Keep the bar steps (⌥⌘[ / ⌥⌘] outside the pop-up) and every other page key. Delete server endpoints that only the pop-up used; keep every endpoint `app/tui/src/client.rs` calls.

Update the dashboard Node tests. In `README.md` and `GLOSSARY.md`, remove every mention of the pop-up and its keys, including the GLOSSARY "Jump pop-up" entry. Leave `specs/` untouched.

### T14: Write the worktree notes to `.jam-factory`
- source: deferred E5
- status: done
- commit: .@72c6c48

`app/core/src/server/notes.rs` writes `pr.md` and `issue.md` to the worktree's `.nogit/` folder. Write them to the worktree's `.jam-factory/` folder instead.

Git ignores `.jam-factory/` through `.jam-factory/.gitignore`, which holds `*`. The agent-state hook writes that file, but a checkout can write a note before any agent runs. So when the notes code creates the folder, it also writes `.jam-factory/.gitignore` with `*` if the file is missing, and leaves an existing one alone.

Update the tests in `notes.rs`, `prs.rs` and `worktrees.rs` that read `.nogit/…`. Add a test that the `.gitignore` is written when missing and kept when present. Update `README.md` if it names these notes.
