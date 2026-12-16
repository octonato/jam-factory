# Spec: remove Jam Board Desktop

## Goal

Delete Jam Board Desktop, the Tauri app in `app/src-tauri`. `jam-factory-server` keeps serving `dashboard.html`, and I open it in a normal browser. The page's job is to read sessions as HTML. The terminal TUI (`jam-board`), my editor and Rex cover everything else: terminals, editors, lazygit, reviews, branch refresh, checkouts and worktree creation.

## Goals

1. Remove the Desktop App: the `src-tauri` crate, its workspace entry, its Cargo dependencies, the `jam-board://` link, and every `just` recipe step that builds, signs or installs `Jam Board Desktop.app`.
2. Remove the terminal from the page and from the server:
   - The page's Terminal item, terminal tabs, the xterm assets (`xterm.js`, `xterm.css`, `addon-fit.js`), and the terminal marks and counts on the home page and the PRs page.
   - The server's PTY, terminal and terminals modules, and the WebSocket upgrade in `server/mod.rs`.
   - The `terminalWrapper` config.
3. Strip the page's action buttons. Keep only:
   - the **GitHub** link, which opens GitHub in a new browser tab,
   - **Archive** on the session strip, with its Commit and archive dialog,
   - **Submit** in the viewer of a review round's `submit.md`.
   Remove lazygit, iTerm, Zed, IntelliJ, Review, Refresh branch, Refresh PR, Check out, New worktree (`+` and `b`), the new-window icon and the dismiss bell. Remove their keyboard shortcuts too.
4. Keep every page: the home page, the PRs page, the PR page and the worktree page. Each loses only the removed buttons, the terminal and the Desktop-only parts.
5. Remove the Desktop-only parts of the page: everything behind `window.__TAURI__`, such as the GitHub item and GitHub view (a Tauri webview), new windows, ⌘-click to open a window, standalone windows and the Go menu keys.
6. TUI:
   - `o` on a worktree row opens the row's worktree page in the browser. This is today's `⌥o` action.
   - `⌘o` on a worktree row opens the branch's PR on GitHub in any state: open, closed or merged.
   - `⌘enter` and `⌥o` on a worktree row do nothing.
   - The help lists the new keys.
7. Update `README.md`, `GLOSSARY.md`, the justfiles and `try-branch` to match. The page is "the Jam Board page" or "the browser page", not Jam Board Desktop.

## Non-goals

- No change to the factory skills, the MCP server or the session files.
- No change to the TUI keys other than `o`, `⌘o`, `⌥o` and `⌘enter` on a worktree row.
- No new page features. The page keeps its current look for what remains.
- The server keeps the API endpoints the TUI uses, such as `open` for `e` and `i`, PRs, issues, marks, worktrees and checkout.

## Constraints

- `just build` passes in `app/`: fmt, clippy with `-D warnings`, the dashboard Node tests and the Rust tests.
- Delete server endpoints, Rust modules and dashboard code that only the removed features use. Leave no dead code. Keep endpoints the TUI still calls.
- The page must work in a browser served from `http://127.0.0.1:{port}`. The server's `Host` check stays.

## Approaches for `⌘o`

The TUI's rows only know open PRs, so a closed or merged PR shows "has no open PR" today.

- **A. The TUI runs `gh pr view {branch} --repo {github owner/name} --web`.** `gh pr view` with a branch name finds the latest PR of that head branch in any state, and `--web` opens it. No server change. **Picked**: one code path, no new endpoint.
- B. A new server endpoint runs `gh pr list --head {branch} --state all` and returns the URL. Rejected: more code, and only one caller.
- C. Open the known open PR directly, and fall back to A. Rejected: two code paths for one key.

When `gh` fails, for example because the branch has no PR, the TUI shows `gh`'s error as a notice.

## Decisions

- Keep all pages and strip their buttons. I chose this over keeping only the session reader.
- Keep Archive and Submit. They act on the session, not on the worktree, and no other tool archives a session or posts a review comment.
- `⌘o` uses `gh pr view --web` (approach A).

## Assumptions

- `jb` stays and opens the worktree's page in the default browser with `open`, instead of a Desktop window. Its checks stay: the folder must be a linked worktree of a checkout in `repos`.
- The worktree page opens on its first session. With no session, it shows the worktree card and a short "no sessions" line.
- The GitHub button on the worktree card opens the PR when the branch has an open PR, else the branch on GitHub, in a new tab, as the page decides today in a browser.
- The page loses the keys of the removed buttons: `g`, `e`, `i`, `t`, `r`, `u`, `c`, `b`, `d` and the dismiss `x`, plus ⌘T, ⌘G, ⌘N, ⌘0 and ⇧⌘T. Navigation keys, `?`, `a` (archive), `s` (submit), ⇧⌘B and ⇧⌘W stay. The jump pop-up loses its Terminals tab.
- The page loses Delete worktree and Start work on issue (the GitHub pop-up). The TUI has `d` and the issue worktree action.
- Lesson citations keep opening files in Zed or IntelliJ through the `open` endpoint. They are links in the content, not buttons.
- `config.json` keeps reading `githubSignInHosts` and `terminalWrapper` without error, but ignores them. The README drops them.
- The `try-branch` script runs the branch's server and prints the page URL, instead of running a branch Desktop App.

## How to check

- `cd app && just build` passes.
- `app/src-tauri` is gone, and `rg -i "tauri|jam-board-desktop|xterm"` over `app/` and the docs finds nothing but release history.
- In a browser at `http://127.0.0.1:8731/dashboard.html`, the home page, a PRs page, a PR page and a worktree page render. The worktree page shows sessions with the GitHub, Archive and Submit buttons only.
- TUI tests cover `o` → page URL, `⌘o` → `gh pr view {branch} --repo {owner/name} --web`, and `⌘enter`/`⌥o` → no action.
