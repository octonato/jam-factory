# Tasks: session-20261216-1814-2407750

### T1: Server issue listing and the colon slug rule
- source: plan task 1
- status: done
- commit: .@fc27165

Files: `app/core/src/server/issues.rs`, the server router (`app/core/src/server/mod.rs` or `api.rs`, where `/api/issues/view` is routed), `app/core/tests/server.rs` if routes are tested there.

- Add `GET /api/issues?path=<main checkout>` (spec goal 1). Run `gh issue list --state open --limit 20 --json number,title,author,assignees,body,url` in the main checkout with the injected runner. Answer a JSON list of `{ number, title, author, assignees, body, url, slug }`, where `author` is the login and `assignees` the list of logins. 404 for an unconfigured path, 500 with the message for a `gh` failure or a parse failure.
- Change `slug` (spec goal 2): drop the title up to and including the first `:`. When the rest has no words, use the whole title.

Tests:
- `slug` cases: `feat(tui): add issues` → `add-issues-{n}`; a title with two colons drops only the first part; `Fix:` with nothing after falls back to the whole title; the existing cases without a colon keep their slug. Update the existing case with a colon to the new rule.
- The list route: the `gh` call and its arguments, the reply shape with author and assignee logins and slugs, a 404 for an unconfigured path, a 500 for a `gh` failure and for bad JSON.

### T2: TUI client, model and actions for issues
- source: plan task 2
- status: done
- commit: .@fd9e037

Files: `app/tui/src/model.rs`, `app/tui/src/client.rs`, `app/tui/src/actions.rs`, `app/tui/src/app.rs` (the `Action` and `Outcome` enums only), `app/tui/src/run.rs` if outcomes are dispatched there.

- Add an `Issue` model with number, title, author, assignees, body, url and slug.
- Add `Api::issues(main)` calling `GET /api/issues?path=` with the long timeout. Add an `issue` argument to `add_worktree`, sent as `&issue=N` when present.
- Add `Action::ListIssues { main }`, which runs off the UI thread and ends in a new `Outcome::Issues { main, issues }`, or in the footer error on failure.
- Add `Action::NewIssueWorktree { main, issue number, slug }` that calls `add_worktree` with the issue. It opens no Rex session.
- Store the outcome's issues per main checkout in `App` (`set_outcome`). Nothing draws them yet.

Tests: the client builds the right targets; `ListIssues` gives the issues or the error; `NewIssueWorktree` passes the name and the issue; the existing `NewWorktree` passes no issue.

### T3: Pane 3 tabs and the Issues tab
- source: plan task 3
- status: done
- commit: .@da7933f

Files: `app/tui/src/app.rs`, `app/tui/src/ui.rs`, `app/tui/src/filter.rs` if the matcher needs a new entry point.

- Pane 3 holds an active tab, `Prs` or `Issues` (spec goals 3 to 6). `[` and `]` switch it when pane 3 has the focus, and wrap. Each tab keeps its own filter and selection. The tab stays across repo changes.
- Enter on a repo line or a main line gives `ListPrs` on the PRs tab and `ListIssues` on the Issues tab, and focuses pane 3.
- When the Issues tab shows a repo with no listing yet, give `ListIssues` once (spec goal 8). Do not repeat it while it runs.
- Draw the tab title in lazygit style: `PRs` and `Issues`, the active one highlighted, plus the repo name. Draw the Issues columns: number, title, author, assignees joined with `, ` (goal 7). Show a loading text before the first listing and an empty text without issues (goal 9).
- `/` filters the issues on number, title, author and assignees. Esc clears it (goal 10).
- ↑↓, `j`/`k` and clicks move and select. The selection stays on its issue across listings (goal 11).
- `o` gives `Browse` with the issue URL. `t` gives `NewIssueWorktree` with the slug (goals 13 and 14).

Tests: `[`/`]` switch and wrap only with pane 3 focused; the tab and each filter survive repo changes; Enter lists the active tab; the first show lists once; the filter matches each of the four columns; `o` and `t` give their actions; a click selects an issue.

### T4: Issue modal
- source: plan task 4
- status: done
- commit: .@ac78e7f

Files: `app/tui/src/app.rs`, `app/tui/src/ui.rs`, `app/tui/src/run.rs` if it gates mouse events on dialogs.

- Enter, or a second click on the same issue within `DOUBLE_CLICK`, opens the issue modal (spec goal 12). Its title is `#{number} {title}`. Its body is the issue body as wrapped plain text.
- ↑↓ and `j`/`k` scroll it within its frame. Esc closes it. `o` gives `Browse` with the issue URL. Other keys do nothing. Ctrl-c still quits.
- Clicks do nothing while it is open.
- Close a gap T3 left: the first issue listing starts only on a key or a click. When a new board moves the repo selection, or `]` is pressed before the first board, the Issues tab shows "Loading…" until the next input. Make `run.rs` ask the app for its pending listing after each board too, so the first listing starts without input.

Tests: the first listing starts after a board that moves the repo selection; Enter and a double click open the modal; scrolling stops at the ends; Esc closes it; `o` opens the issue; clicks are ignored while it is open.

### T5: Help page and glossary
- source: plan task 5
- status: done
- commit: .@22aab31

Files: `app/tui/src/help.rs`, `GLOSSARY.md`, `README.md` if it lists the TUI keys.

- Add the tab keys `[` and `]` and the Issues tab keys `/`, Esc, Enter, `o`, `t` to the help page. Add the modal keys.
- In `GLOSSARY.md`, rename **PRs pane** to the pane 3 term with its two tabs, add **Issues tab** and **Issue modal**, and update **Filter** and any entry that names the PRs pane.

Tests: the help page tests, if any check its sections.

### T6: Revert the colon rule in the issue slug
- source: request
- status: done
- commit: .@8aef2cf

The issue worktree name follows the Desktop rule, unchanged. Revert the colon rule that T1 added to `slug` in `app/core/src/server/issues.rs`: `slug` gives the first 4 lowercase title words joined by `-`, then `-{number}`, and `issue-{number}` for a title without words, as before T1. Remove the `slug_words` helper if nothing else needs it.

Restore the slug test cases that T1 changed to their values before T1: `"[FOO] Add rate-limit: per tenant, configurable"` #45 gives `foo-add-rate-limit-45`, and `"Élan: café crème"` #3 gives `élan-café-crème-3`. Remove the colon-rule cases T1 added. Keep the `/api/issues` route tests, and update any slug value in them to the restored rule.

Change no Desktop code and no README text.

### T7: A failed issue listing leaves the Issues tab on "Loading…" for good
- source: round 1 F1
- status: done
- commit: .@714538b

Problem: `ListIssues` fails with a bare `Err(String)` (app/tui/src/actions.rs:53), so the app never learns which main checkout failed. The main stays in `issue_requests` and never gets an entry in `issues`, so `first_issues_listing` (app/tui/src/app.rs:801, 801-813) returns `None` for that repo from then on. The tab shows "Loading…" (app/tui/src/ui.rs:497), and `App::key` clears the footer error on the next key (app.rs:552), so the user sees neither the cause nor a retry. Triggers: a repo with issues turned off, an expired `gh` login, a network error, or the 120 s `LIST_TIMEOUT`.

Location: app/tui/src/app.rs:801 (801-813), app/tui/src/actions.rs:53, app/tui/src/ui.rs:497.

Suggested fix: make the failure carry its main checkout, for example `Outcome::IssuesFailed { main, error }`, or have `ListIssues` always return `Outcome::Issues { main, result }`. Keep the error per main and show it in the tab in place of "Loading…". Let a later show of the tab, or Enter, list again. Do not just drop the main from `issue_requests` without storing the error, or every key starts a new `gh` call.

Tests: a failed listing shows its error in the Issues tab after the next key; showing the tab again for that repo, or Enter, lists it again once; a key that does not show the tab again starts no new listing.

### T8: Nothing refreshes the Issues tab on its own
- source: deferred E2
- status: done
- commit: .@c671fb7

Problem: each repo gets one issue listing per session, and `⌘r` lists only PRs (`Action::RefreshPrs`, app/tui/src/app.rs:688). A new GitHub issue shows only after Enter on a main line.

Location: app/tui/src/app.rs:801.

Suggested fix: make `⌘r` list the issues of the shown repo when the Issues tab is active, and the PRs as before on the PRs tab. Notes: the user chose Fix and gave no other detail.

### T9: `t` on an issue asks for no worktree name
- source: deferred E4
- status: done
- commit: .@36d9a47

Problem: `t` on an issue creates the worktree at once from the slug (`Action::NewIssueWorktree`, app/tui/src/app.rs:794). Desktop asks for the name with the slug filled in.

Location: app/tui/src/app.rs:794.

Suggested fix: `t` opens a confirm dialog with the issue's slug filled in as the worktree name. The user can edit the name. Enter gives `NewIssueWorktree` with the issue number and the entered name. Esc cancels. Reuse the name dialog of `Dialog::NewWorktree` (app/tui/src/app.rs:649) where it fits, and keep the issue number with the dialog. Notes: the user chose Fix and asked for a dialog that confirms the slug.

Tests: `t` opens the dialog with the slug filled in; Enter gives `NewIssueWorktree` with the number and the edited name; Esc gives no action; the help page lists the dialog keys if it lists the name dialog.
