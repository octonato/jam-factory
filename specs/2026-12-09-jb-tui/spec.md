# Spec: Jam Board TUI (MVP)

## Goal

Add `jam-board-tui`, a terminal UI in the style of lazygit. It shows the ongoing work I need to monitor, not repos:

- my worktrees, with or without a PR
- the PRs of other people that I review, each in its worktree

Each row shows whether something needs my action. Keys on a row open the worktree in my tools.

The TUI is a client of `jam-factory-server`. It reads its data from the server's HTTP API and computes nothing the server already computes. The `jb` binary stays as it is.

## Scope

In scope:

- The new crate `app/tui`, with the binary `jam-board-tui`.
- A server change: the watch thread also watches my own PRs, for the pane 1 action mark.
- Moving the `jam-board://open` link code from `jb` into the core crate, so both binaries share it.
- The install recipe, and new glossary entries.

Out of scope:

- Remote Rex sessions.
- Session stages, session files or any other Jam Board page.
- PRs that no worktree holds, and review requests from GitHub.
- Creating, checking out or deleting worktrees.

## Architecture

### Crate

`app/tui` is a member of the `app/` Cargo workspace. Its package and binary are both named `jam-board-tui`. It uses ratatui and crossterm, as octodeck does. It depends on `jam-board-core` and `jam-factory-store`.

### Config

At start, the TUI reads `~/.jam-factory/config.json` with the store crate's `root` functions, as `jb` does:

- the server port, with `resolve_port`
- the GitHub user, with `resolve_github_user`

When the config is missing or invalid, or holds no GitHub user, the TUI prints the error on stderr and exits with a failure, before it draws anything.

### Data

All data comes from `jam-factory-server` on `127.0.0.1:{port}`:

| Call | Gives |
|---|---|
| `GET /api/repos` | the main checkouts in config order, with `org`, `repo`, `path` and their linked worktrees (`path`, `branch`) |
| `GET /api/prs/cached?path={main checkout}` | the repo's cached open PRs, without a `gh` call; `prs: null` before the first listing |
| `GET /api/prs?path={main checkout}` | the repo's open PRs, listed with `gh`; it also fills the cache |
| `GET /api/notifications` | the action marks of both panes |

Polling:

- Every 5 seconds: `/api/repos`, `/api/notifications` and `/api/prs/cached` for each main checkout.
- Every 5 minutes, at start, when a repo's cache is `null`, and on `r`: `/api/prs` for each main checkout.
- Only `/api/prs` makes the server call `gh`. The 5-second polls only reach the server.
- A background thread makes the calls and sends the results to the UI thread. The UI never blocks on the server.

### Pane split

The TUI matches each linked worktree to an open PR of its main checkout. A PR matches when its `branch` equals the worktree's branch.

- **Pane 1** holds each worktree with no matching PR, or with a matching PR whose author is the GitHub user.
- **Pane 2** holds each worktree with a matching PR whose author is someone else.

Main checkouts never show in either pane. A worktree with a detached HEAD goes to pane 1 without a PR.

### Server change: own-PR watches

The watch thread in `app/core/src/server/watch.rs` already watches the PRs I review. It now also watches my own PRs:

- It registers a watch for each linked worktree whose branch holds an open PR authored by the config's GitHub user.
- It sets the watch's mark when someone other than the GitHub user posts a review or a comment on the PR after the watch's last dismissal. Reviews, review comments and issue comments all count. Comments and reviews by the GitHub user never set the mark.
- A new watch starts without a mark. The activity before registration counts as dismissed.
- The watch ends when the PR is merged or closed, or its worktree is removed, as review watches do.
- Commits never set the mark of an own-PR watch.

`GET /api/notifications` keeps its `notifications` and `reviewed` fields unchanged, and adds an `own` field. `own` lists each own-PR watch with a mark, with `repo`, `number` and `worktree`.

`POST /api/notifications/dismiss?path={worktree}&number={N}` dismisses the mark of either kind of watch.

The watches file keeps own-PR watches next to review watches. A watches file written before this change still loads, and its watches keep their behavior.

## Screen

```
┌ 1 My work ──────────────────────────────────────────────────────────┐
│ ● octonato/jam-factory  jb-tui       #212 Jam Board TUI   ✓  changes │
│   octonato/jam-factory  fix-footer                                   │
├ 2 Reviews ──────────────────────────────────────────────────────────┤
│ ● acme/foo              #4120 alice  Rate limit the gateway   ✗      │
└─────────────────────────────────────────────────────────────────────┘
 z zed  i intellij  g lazygit  t rex  j board  esc dismiss  r refresh  q quit   v0.1.5
```

The layout is a guide. The implementation may change spacing and glyphs.

### Panes

- Pane 1, titled `1 My work`, sits on top. Pane 2, titled `2 Reviews`, sits below it.
- One pane has the focus. Its border is highlighted, and it shows the selected row.
- Pane 1 has the focus at start.

### Rows

A pane 1 row shows:

- the action mark
- `org/repo`
- the worktree's branch, or the short sha when HEAD is detached
- when a PR matches: `#N`, the title, a draft tag, the CI state and the review state

A pane 2 row shows:

- the action mark
- `org/repo`
- `#N`, the PR author and the title
- the CI state

The action mark is an orange `●` when something needs action. Otherwise the column is blank.

- In pane 1, the row has a mark when `own` in `/api/notifications` lists its worktree and PR.
- In pane 2, the row has a mark when `notifications` in `/api/notifications` lists its worktree and PR.

### Order

Rows follow the repos' config order, then the branch in alphabetical order. A mark never moves a row.

### Selection

- The selection stays on the same worktree across refreshes.
- When the selected worktree disappears, the selection moves to the row that now holds its position, or to the last row.
- Each pane keeps its own selection.

### Empty states

- Pane 1 with no row shows "No worktrees".
- Pane 2 with no row shows "No PRs under review".
- Before the first data arrives, both panes show "Loading…".

### Footer

The footer lists the keys. Its right end shows `v{version}`, the `BUILD_VERSION` of `jam_board_core::version`.

The footer also shows the last error, in place of the key list, until the next key press or until the cause clears.

## Keys

| Key | Action |
|---|---|
| `1` | focus pane 1 |
| `2` | focus pane 2 |
| `↑`, `↓` | move the selection in the focused pane |
| `z` | open the selected worktree in Zed: `POST /api/open/zed?path={worktree}` |
| `i` | open the selected worktree in IntelliJ: `POST /api/open/intellij?path={worktree}` |
| `g` | suspend the TUI, run `lazygit` in the selected worktree, then restore the TUI |
| `t` | open the selected worktree's Rex session, as **Rex** says |
| `j` | open the selected worktree in Jam Board Desktop: `open jam-board://open?path={worktree}` |
| `Esc` | dismiss the selected row's mark: `POST /api/notifications/dismiss?path={worktree}&number={N}` |
| `r` | refresh the PRs of every repo now, with `/api/prs` |
| `q` | open the quit dialog |
| `Ctrl+C` | quit at once, from any state |

The row keys do nothing when the focused pane has no row. `Esc` does nothing when the selected row has no mark.

### Quit dialog

`q` opens a centered dialog, as in octodeck: ` Quit jam-board-tui?  Confirm (q), Cancel (n/Esc) `.

- `q` quits.
- `n` or `Esc` closes the dialog.
- The dialog ignores every other key.

After a dismiss, the TUI fetches `/api/notifications` at once.

### Rex

`t` uses the local `rex` CLI. It ignores remote servers.

The session label is `{author}@{org}/{repo}/{branch}`:

- `author` is the GitHub user in pane 1, with or without a PR, and the PR author in pane 2.
- `org` and `repo` are the main checkout's, as `/api/repos` gives them.
- `branch` is the last `/`-separated segment of the worktree's branch, or the short sha when HEAD is detached.

For example: `octonato@octonato/jam-factory/jb-tui`.

Steps:

1. Find the session: `rex api call session.list '{}'`, then take the first session whose `label` equals the label.
2. If none matches, create it with `rex api call session.create`. The session has the label and one window, labelled with the branch. The window holds one `com.superlogical.terminal.shell` block with `cwd` set to the worktree.
3. Find the Rex app: `rex api call client.list '{"kinds": ["app"]}'`. Skip clients with `connection_state: "lost"`. Prefer one with `info.platform == "macos"`.
4. Switch the app to the session: `rex -C {client id} do session.select session_id={session id}`.

When no app is connected, the footer says the session exists, but no Rex app is connected.

### Jam Board link

`jb`'s `link` function moves to `jam-board-core`. `jb` and the TUI both use it to build `jam-board://open?path={worktree}`. The TUI opens the link with the macOS `open` command.

## Errors

- The server is unreachable or answers with an error: the panes keep their last data. The footer says `jam-factory-server not reachable on port {port}`, or gives the server's error. Polling goes on, and the TUI recovers when the server answers again.
- `/api/repos` or `/api/prs` answers with an `error` field: the footer shows it. Pane rows from other repos still show.
- A key action fails, such as Rex, lazygit, `open`, an open call or a dismiss: the footer shows the error. The TUI keeps running.
- The TUI restores the terminal on every exit, including a panic.

## Testing

- Unit tests cover the pure logic: the pane split, row building, order, keeping the selection, the Rex label and the Rex call sequence.
- The TUI runs external programs through a command runner trait. Tests check the Rex, lazygit and `open` calls with a stub runner.
- The HTTP client is tested against a stub server on a local port.
- A few rendering tests use ratatui's `TestBackend`. They cover a populated screen, the empty states and the footer with the version.
- `watch.rs` gets tests for own-PR watches, in the style of the existing ones: registration, a review or comment by someone else, the GitHub user's own activity being ignored, dismissal, the end of the watch and loading an old watches file.
- `jb`'s existing link test moves with the link code and still passes.

## Build and install

- `just check` and `just test` cover the new crate as a workspace member.
- `deploy-board` also builds `jam-board-tui` with `cargo build --release -p jam-board-tui` and copies it to `~/.local/bin`.
- The README's install section names the new binary.

## Glossary

Add to `GLOSSARY.md`, under **Jam Board**:

- **Jam Board TUI**: the terminal app `jam-board-tui`. It shows my worktrees and the PRs I review, and opens them in my tools.
- **My work pane**: the top pane of the Jam Board TUI. It lists my worktrees, with or without a PR.
- **Reviews pane**: the bottom pane of the Jam Board TUI. It lists the worktrees that hold other people's PRs.
- **Action mark**: the orange dot on a Jam Board TUI row that needs action. On my PR, someone else reviewed or commented. On a PR I review, the author pushed commits or someone commented.
- **Own-PR watch**: the server's record of my open PR in a linked worktree. It notes reviews and comments by other people since my last dismissal.

## Assumptions

- The TUI runs on macOS, where Zed, IntelliJ, the `open` command and the Rex app live. On Linux it builds and its tests pass, but its key actions may fail.
- A PR matches a worktree by branch name only. A cross-repository PR whose head branch name equals a local branch matches too.
- Two Rex sessions may share a label. The TUI takes the first match, which is the oldest.
