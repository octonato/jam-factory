# Verify: 0242e9c..HEAD

- target: 0242e9c..HEAD
- repo: /Users/renato/Sources/octonato/jam-factory/issues-listing
- branch: octonato/issues-listing
- head: 8aef2cf
- pr: none
- run: factory:octonato/jam-factory/issues-listing/session-20261216-1814-2407750/round-1/

## Reviewers

- jam:independent-reviewer: 2238 changed lines
- jam:requirements-reviewer: 2238 changed lines

## Findings

### F1: A failed issue listing leaves the Issues tab on "Loading…" for good
- severity: **should-fix**
- location: app/tui/src/app.rs:801 (801-813)
- source: **jam:independent-reviewer, jam:requirements-reviewer**

`ListIssues` fails with a bare `Err(String)` (app/tui/src/actions.rs:53), so the app never learns which main checkout failed. The main stays in `issue_requests` and never gets an entry in `issues`, so `first_issues_listing` returns `None` for that repo from then on. The tab shows "Loading…" (app/tui/src/ui.rs:497), and `App::key` clears the footer error on the next key (app.rs:552), so the user sees neither the cause nor a retry.

**Evidence:** Both reviewers ran a probe test at 8aef2cf, and it passed. The probe selects the Issues tab and gets `ListIssues { main: "/m" }`. It then applies `Err("the o/r repository has disabled issues")` through `apply` (app/tui/src/run.rs:269). After `[`, `]`, Down and `j`, every key gives `None`. A new board also gives `None`. `app.error()` is `None`, `app.issues("/m")` is `None`, and the pane renders `Loading…`. Common triggers are a repo with issues turned off, an expired `gh` login, a network error, or the 120 s `LIST_TIMEOUT`. Only Enter on a main line lists again (app.rs:846), and nothing tells the user. The PRs tab does not share this flaw: the poll lists PRs again every cycle and sets the error again each time (app/tui/src/poll.rs:108).

**Suggested fix:** Make the failure carry its main checkout, for example `Outcome::IssuesFailed { main, error }`, or have `ListIssues` always return `Outcome::Issues { main, result }`. Keep the error per main and show it in the tab in place of "Loading…". Let a later show of the tab, or Enter, list again. Do not just drop the main from `issue_requests` without storing the error, or every key starts a new `gh` call.

## Dropped

- F2: TUI fixtures use the reverted slug `add-issues-12` (app/tui/src/actions.rs:346, actions.rs:731, app/tui/src/client.rs:688): fails rule 4: the TUI passes the slug through as opaque data, and no behaviour or test goes wrong. The server test at app/core/src/server/issues.rs:407 checks the real rule.
- F3: Four doc comments still say "PRs pane" (app/tui/src/ui.rs:618, ui.rs:1976, app/tui/src/app.rs:1351, app.rs:1361): fails rule 1: `git blame` shows all four lines come from base 0242e9c, and the diff does not touch them.

## Open questions

- Q1 (F1): After a failed issue listing, should the Issues tab list again when the user shows it again, or only on Enter on a main line?
- Q2: Nothing refreshes the Issues tab on its own. Each repo gets one listing per session, and `⌘r` lists only PRs. A new GitHub issue shows only after Enter on a main line. Is that intended, or should `⌘r` or a tab switch list the issues again?
- Q3: Commit fc27165 changes `slug` and says the Desktop issue view gets the new names. Commit 8aef2cf reverts that change. Do you plan to squash the branch, so the history does not hold a Desktop change and its revert?
- Q4: `t` on an issue creates the worktree without asking for a name. Desktop asks for the name with the slug filled in. Is the difference intended?
