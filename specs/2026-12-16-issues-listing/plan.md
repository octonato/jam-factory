# Plan: Issues tab in pane 3 of the Jam Board TUI

Spec: `spec.md`. Each task leaves the build, the tests and the formatter check green.

### Task 1: Server issue listing and the colon slug rule

Files: `app/core/src/server/issues.rs`, the server router (`app/core/src/server/mod.rs` or `api.rs`, where `/api/issues/view` is routed), `app/core/tests/server.rs` if routes are tested there.

- Add `GET /api/issues?path=<main checkout>` (spec goal 1). Run `gh issue list --state open --limit 20 --json number,title,author,assignees,body,url` in the main checkout with the injected runner. Answer a JSON list of `{ number, title, author, assignees, body, url, slug }`, where `author` is the login and `assignees` the list of logins. 404 for an unconfigured path, 500 with the message for a `gh` failure or a parse failure.
- Change `slug` (spec goal 2): drop the title up to and including the first `:`. When the rest has no words, use the whole title.

Tests:
- `slug` cases: `feat(tui): add issues` → `add-issues-{n}`; a title with two colons drops only the first part; `Fix:` with nothing after falls back to the whole title; the existing cases without a colon keep their slug. Update the existing case with a colon to the new rule.
- The list route: the `gh` call and its arguments, the reply shape with author and assignee logins and slugs, a 404 for an unconfigured path, a 500 for a `gh` failure and for bad JSON.

### Task 2: TUI client, model and actions for issues

Files: `app/tui/src/model.rs`, `app/tui/src/client.rs`, `app/tui/src/actions.rs`, `app/tui/src/app.rs` (the `Action` and `Outcome` enums only), `app/tui/src/run.rs` if outcomes are dispatched there.

- Add an `Issue` model with number, title, author, assignees, body, url and slug.
- Add `Api::issues(main)` calling `GET /api/issues?path=` with the long timeout. Add an `issue` argument to `add_worktree`, sent as `&issue=N` when present.
- Add `Action::ListIssues { main }`, which runs off the UI thread and ends in a new `Outcome::Issues { main, issues }`, or in the footer error on failure.
- Add `Action::NewIssueWorktree { main, issue number, slug }` that calls `add_worktree` with the issue. It opens no Rex session.
- Store the outcome's issues per main checkout in `App` (`set_outcome`). Nothing draws them yet.

Tests: the client builds the right targets; `ListIssues` gives the issues or the error; `NewIssueWorktree` passes the name and the issue; the existing `NewWorktree` passes no issue.

### Task 3: Pane 3 tabs and the Issues tab

Files: `app/tui/src/app.rs`, `app/tui/src/ui.rs`, `app/tui/src/filter.rs` if the matcher needs a new entry point.

- Pane 3 holds an active tab, `Prs` or `Issues` (spec goals 3 to 6). `[` and `]` switch it when pane 3 has the focus, and wrap. Each tab keeps its own filter and selection. The tab stays across repo changes.
- Enter on a repo line or a main line gives `ListPrs` on the PRs tab and `ListIssues` on the Issues tab, and focuses pane 3.
- When the Issues tab shows a repo with no listing yet, give `ListIssues` once (spec goal 8). Do not repeat it while it runs.
- Draw the tab title in lazygit style: `PRs` and `Issues`, the active one highlighted, plus the repo name. Draw the Issues columns: number, title, author, assignees joined with `, ` (goal 7). Show a loading text before the first listing and an empty text without issues (goal 9).
- `/` filters the issues on number, title, author and assignees. Esc clears it (goal 10).
- ↑↓, `j`/`k` and clicks move and select. The selection stays on its issue across listings (goal 11).
- `o` gives `Browse` with the issue URL. `t` gives `NewIssueWorktree` with the slug (goals 13 and 14).

Tests: `[`/`]` switch and wrap only with pane 3 focused; the tab and each filter survive repo changes; Enter lists the active tab; the first show lists once; the filter matches each of the four columns; `o` and `t` give their actions; a click selects an issue.

### Task 4: Issue modal

Files: `app/tui/src/app.rs`, `app/tui/src/ui.rs`, `app/tui/src/run.rs` if it gates mouse events on dialogs.

- Enter, or a second click on the same issue within `DOUBLE_CLICK`, opens the issue modal (spec goal 12). Its title is `#{number} {title}`. Its body is the issue body as wrapped plain text.
- ↑↓ and `j`/`k` scroll it within its frame. Esc closes it. `o` gives `Browse` with the issue URL. Other keys do nothing. Ctrl-c still quits.
- Clicks do nothing while it is open.

Tests: Enter and a double click open the modal; scrolling stops at the ends; Esc closes it; `o` opens the issue; clicks are ignored while it is open.

### Task 5: Help page and glossary

Files: `app/tui/src/help.rs`, `GLOSSARY.md`, `README.md` if it lists the TUI keys.

- Add the tab keys `[` and `]` and the Issues tab keys `/`, Esc, Enter, `o`, `t` to the help page. Add the modal keys.
- In `GLOSSARY.md`, rename **PRs pane** to the pane 3 term with its two tabs, add **Issues tab** and **Issue modal**, and update **Filter** and any entry that names the PRs pane.

Tests: the help page tests, if any check its sections.
