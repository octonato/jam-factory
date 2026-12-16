# Plan: remove Jam Board Desktop

The spec is `spec.md` in this session. Read it first. Each task leaves `cd app && just build` green. Work in `/Users/renato/Sources/octonato/jam-factory/remove-desktop-app`.

### Task 1: TUI keys for the browser page and any-state PRs

Files: `app/tui/src/app.rs`, `app/tui/src/actions.rs`, `app/tui/src/help.rs`, and `app/tui/src/client.rs` if needed.

- In `row_action`, `o` with no modifiers gives `Action::Page { worktree }`. `⌥o` and `⌘enter` give no action.
- `⌘o` gives a new action that opens the branch's PR in any state. It carries the branch and the repo's GitHub `owner/name` (the same name `RepoRow::pr_url` uses). The action runs `gh pr view {branch} --repo {owner/name} --web` through the runner. On failure, it shows `gh`'s error as a notice. It no longer needs `row.pr`, so drop the "has no open PR" notice.
- Delete `Action::Board` and `open_board`. Drop the `open_link` import from the TUI if nothing else uses it.
- Help: `o` reads "Open the worktree page in the browser", `⌘o` reads "Open the branch's PR on GitHub". Remove the `⌘enter` entry.
- Tests: update the tests that pressed `o`, `⌥o`, `⌘o` and `⌘enter` on a row. Add tests that `o` gives `Page`, `⌘o` gives the new action for a row without an open PR, `⌥o` and `⌘enter` give `None`, and the new action runs `gh` with exactly `pr view {branch} --repo {owner/name} --web`.

### Task 2: delete the Tauri app and the `jam-board://` link

Files: `app/src-tauri/` (delete), `app/Cargo.toml`, `app/Cargo.lock`, `app/.gitignore`, `app/ui/index.html` (delete if only Tauri uses it), `app/core/src/link.rs`, `app/core/src/lib.rs`, `app/jb/src/main.rs`, `app/justfile`, the root `justfile`, `try-branch`, `app/tui/src/actions.rs` if it still uses the link.

- Remove `src-tauri` from the workspace members and delete the folder. Run `cargo update --workspace` so `Cargo.lock` drops the Tauri crates.
- Delete `core/src/link.rs` and its export, unless `jb` needs a helper from it. `jb` opens `http://127.0.0.1:{port}/dashboard.html#/worktree/{encoded path}` in the default browser with `open`. It keeps its checks that the folder is a linked worktree of a checkout in `repos`. It reads the port the way the TUI does (`JAM_FACTORY_PORT`, then config, then 8731). Update its tests.
- `app/justfile`: drop `signing_identity`, `create-signing-cert`, the Tauri build and `/Applications` copy in `deploy-board`, and the `run` recipe that runs `jam-board-desktop`. `deploy-board` keeps installing `jb` and `jam-board`. Drop `cargo tauri` checks from `release`. Fix every recipe comment that names Jam Board Desktop.
- Root `justfile`: fix its recipe comments the same way.
- `try-branch`: build and start only the branch's `jam-factory-server` (and its MCP port), print the page URL `http://127.0.0.1:{port}/dashboard.html`, and keep the server in the foreground until Ctrl+C.
- Remove the Tauri CLI from the repo's `mise` config if it is there.

### Task 3: remove the terminal

Files: `app/core/src/server/{mod.rs,pty.rs,terminal.rs,terminals.rs,api.rs,open.rs}`, `app/core/tests/server.rs`, `app/core/Cargo.toml`, `app/core/dashboard/{dashboard.html,dashboard.test.cjs,xterm.js,xterm.css,addon-fit.js}`, `app/core/src/server/dashboard.rs`.

- Server: delete `pty.rs`, `terminal.rs` and `terminals.rs`. Remove `Terminals` from `Server`, `Shared`, `handle` and `api`. Remove the WebSocket upgrade branch in `serve`. Remove every `/api` endpoint that only terminals use, and the `terminalWrapper` config reading (an unknown `terminalWrapper` key in `config.json` stays harmless). Drop the Cargo dependencies only these modules used.
- Remove the lazygit and iTerm open tools if only the page and terminals used them. Keep the `zed` and `intellij` open tools: the TUI and lesson citations call them.
- Page: delete the Terminal item, the terminal tabs, the term store, the terminal marks and counts on the home page and the PRs page, the terminal font setting, the Terminals tab of the jump pop-up, and every key that opens or selects a terminal. Delete the xterm assets and their `<script>`/`<link>` tags and their embedded entries in `dashboard.rs`.
- A worktree page with no session shows the worktree card and a short "no sessions" line.
- Update the dashboard Node tests and the Rust server tests.

### Task 4: strip the page buttons and the Desktop-only code

Files: `app/core/dashboard/dashboard.html`, `app/core/dashboard/dashboard.test.cjs`, `app/core/src/server/*` for endpoints that become unused, `app/core/tests/server.rs`.

- Remove everything behind `window.__TAURI__`: the GitHub item and GitHub view, new windows, ⌘-click to open a window, standalone windows (`?standalone`), `openMainWindow`, the Go menu keys and the GitHub zoom setting.
- Keep only these buttons: the GitHub link (opens in a new tab with `target="_blank" rel="noopener"`), Archive with its Commit and archive dialog, and Submit. Remove lazygit, iTerm, Zed, IntelliJ, Review, Refresh branch, Refresh PR, Check out, New worktree (`+`, `b`), the new-window icon and the dismiss bell, with their handlers and keys (`g`, `e`, `i`, `t`, `r`, `u`, `c`, `b`, `d`, `x`, ⌘T, ⌘G, ⌘N, ⌘0, ⇧⌘G). Remove Delete worktree and the Start work on issue pop-up. Update the `?` shortcuts list.
- Keep the home page, the PRs page, the PR page, the worktree page, the font buttons, navigation keys, `?`, `a`, `s`, ⇧⌘B and ⇧⌘W.
- Server: delete endpoints and modules only the removed buttons used, such as the branch refresh. Before removing an endpoint, check `app/tui/src/client.rs`: keep every endpoint the TUI calls.
- Update the Node tests and the Rust tests.

### Task 5: docs

Files: `README.md`, `GLOSSARY.md`.

- README: describe the Jam Board page in the browser instead of Jam Board Desktop. Remove the sections on the Desktop App, signing, the terminal, `terminalWrapper`, `githubSignInHosts`, the GitHub tab, the Go menu, new windows, review/refresh/delete/new-worktree from the page and `jb`'s window. Document the TUI's `o` and `⌘o`, the new `jb` and the new `try-branch`. Keep Archive, Commit and archive, and Submit, now on the page.
- GLOSSARY: rename the **Jam Board Desktop** section and entry to the Jam Board page served by `jam-factory-server` and opened in a browser. Delete the entries of removed things: Terminal mark, Terminal item, Terminal wrapper, Branch refresh, GitHub view, the removed Go menu keys and the Terminals tab of the jump pop-up. Update **Main checkout**, **Session**, **Archived session**, **Submit**, **Reviewed chip** and **Bar** to name the page.
- Leave `specs/` untouched: it is release history.
