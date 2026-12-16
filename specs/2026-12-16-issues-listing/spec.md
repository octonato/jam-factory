# Spec: Issues tab in pane 3 of the Jam Board TUI

## Goal

Show the 20 most recent open issues of the selected repo in pane 3, as a second tab next to the PRs. From an issue, read its description, open it on GitHub, or start a worktree for it.

## Today

- Pane 3, `[3]-PRs`, lists the open PRs of the repo selected in pane 2 (`PrsPane`, app/tui/src/app.rs:163). It filters with `/` and acts with `c`, `r` and `o`.
- `GET /api/issues/view?path=&number=` views one issue with `gh issue view` and gives its worktree name from `slug` (app/core/src/server/issues.rs:83): the first 4 lowercase title words joined by `-`, then `-{number}`.
- `POST /api/worktrees?path=&name=&issue=N` creates a worktree and writes the issue note `.nogit/issue.md` (app/core/src/server/worktrees.rs:206). The TUI's `add_worktree` never passes `issue`.
- Only the server calls GitHub. The TUI reads the local server.

## Goals

### Server

1. A new route, `GET /api/issues?path=<main checkout>`, lists the 20 most recent open issues with `gh issue list --state open --limit 20 --json number,title,author,assignees,body,url`. It answers each issue's number, title, author login, assignee logins, body, URL and `slug`. A path that is not a configured main checkout is a 404. A `gh` failure is a 500 with its message, as `/api/issues/view` does.
2. The issue worktree name follows the Desktop rule, unchanged: `slug` gives the first 4 lowercase title words joined by `-`, then `-{number}`. The TUI and `GET /api/issues/view` give the same slug.

### Tabs

3. Pane 3 has two tabs, `PRs` and `Issues`, as in lazygit. Its title shows both, with the active tab highlighted, plus the repo name.
4. With pane 3 focused, `]` shows the next tab and `[` the previous one. They wrap around.
5. The active tab stays when the repo selection in pane 2 changes. Each tab keeps its own filter and selection.
6. Enter on a repo line in pane 2, or on a main line in pane 1, lists the active tab's content fresh and focuses pane 3.

### Issues tab

7. The Issues tab shows the columns number, title, author and assignees. Assignees join with `, `. An issue without assignees shows an empty cell.
8. The first time the Issues tab shows a repo, the TUI lists its issues. Later shows reuse that listing until a fresh one (goal 6). The listing runs off the UI thread. A failed listing shows its error in the footer.
9. Before the repo's first listing, the tab shows a loading text. With no issues, it shows an empty text.
10. `/` filters the issues, as in the PRs tab. The query matches the number, the title, the author and any assignee. Esc clears the filter.
11. ↑↓ and `j`/`k` move. A click selects an issue. The selection stays on its issue across listings.
12. Enter, or a double click on an issue, opens the issue modal. It shows the number and title as its title and the body as text. ↑↓ and `j`/`k` scroll it. Esc closes it. `o` in the modal opens the issue on GitHub.
13. `o` on an issue opens its URL in the browser.
14. `t` on an issue opens the worktree name dialog with the issue's `slug` filled in. Enter creates the worktree with the entered name in the repo's main checkout, with the issue note. Esc cancels. It opens no Rex session, as `t` on a main line does.

### Docs

15. Update the TUI help page with the tab keys and the Issues tab keys.
16. In `GLOSSARY.md`: rename **PRs pane** to the pane 3 term, and add **Issues tab** and **Issue modal**. Update **Filter**.

## Non-goals

- No server cache or poller for issues, and no new-issue marks.
- No markdown rendering in the issue modal.
- No change to Jam Board Desktop, its slug rule or its README text.
- No closed issues and no paging past 20.

## Constraints

- Only the server runs `gh`.
- The server tests inject the runner, as `issues.rs` does.
- Clicks and keys do nothing in pane 3 while the issue modal is open, like the other dialogs.

## Approaches

- **A. The TUI keeps the listing in memory** (picked): a fresh listing returns the issues to the app, which keeps them per repo. No server state.
- **B. A server cache read by the 5 s poll**, as PRs do. It adds a cache and a poll call for data that only changes on request.

## Decisions

- The issue worktree name keeps the Desktop rule, with `-` between words. The request's colon rule is dropped. This session changes no Desktop behaviour.
- `t` on an issue confirms the slug in a name dialog, as Desktop does (deferred E4, task T9).
- `⌘r` on the Issues tab lists the shown repo's issues again (deferred E2, task T8).

## Assumptions

- "Most recent" means the newest open issues, in the order `gh issue list` gives.
- `[` and `]` act only with pane 3 focused.
- The issue modal scrolls and supports `o`. It has no other actions.
