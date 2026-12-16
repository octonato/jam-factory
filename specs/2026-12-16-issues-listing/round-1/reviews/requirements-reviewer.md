NEEDS WORK

## Findings

**should-fix: a failed issue listing leaves the Issues tab on "Loading…" for good, and nothing retries it.** This happens at app/tui/src/app.rs:801 (801-813), at app.rs:254, and at app/tui/src/actions.rs:53.

- **What goes wrong.** `ListIssues` fails with a bare `Err(String)`. `apply` turns that into the footer error, and the app never learns which main checkout failed. That main stays in `issue_requests` and never gets an entry in `issues`. Three things follow:
  - `first_issues_listing` returns `None` for that repo from then on.
  - `empty` keeps showing "Loading…" (app/tui/src/ui.rs:497).
  - `App::key` clears the footer error on the next key, so the cause disappears too.
- **Who hits it, and when.** Any user whose first listing of a repo fails. Causes include an expired `gh` login, a network blip, a `gh` timeout, or a repo with issues turned off (`gh issue list` exits non-zero there). After one key press, the tab says "Loading…" with no error. Switching tabs, moving the selection and new boards never retry. Only Enter on the repo line or main line lists again, and nothing tells the user to do that.
- **Sibling check.** The PRs tab also shows "Loading…" after a failure (deferred as E10 in specs/2026-12-15-pr-pane/deferred.md). It differs in two ways: the poll retries the PR listing every cycle, and it sets the error again each cycle (app/tui/src/poll.rs:108). So the PRs tab recovers and keeps showing the cause. The Issues tab does neither, so the sibling does not follow the same pattern.
- **Evidence.** I added a probe test to `run.rs` in a temporary worktree at 8aef2cf, and it passes. It runs this sequence:
  1. Press `3`, then `]`.
  2. `apply` with a board gives `ListIssues { main: "/m" }`.
  3. `apply` with `[Err("the o/r repository has disabled issues")]` sets `app.error()` to that text.
  4. Press `[`, `]` and Down.
  5. `apply` with a new board gives `None`, and `app.first_issues_listing()` gives `None`.

  It then asserts that `app.error()` is `None` and `app.issues("/m")` is `None`, and both hold. The existing test `the_issues_tab_shows_loading_then_empty_texts` shows that `issues(main) == None` renders "Loading…".
- **Fix.** Make the failure carry its main checkout, for example `Outcome::IssuesFailed { main, error }`, or have `ListIssues` always return `Outcome::Issues { main, result }`. Keep the error per main and show it in the tab instead of "Loading…". Let a later show of the tab, or Enter, retry the listing. Do not drop the main from `issue_requests` without storing the error: every key would then start a new `gh` call.

## Questions

- **Stale issue lists.** Each repo's issues are listed once per session. ⌘r lists only PRs, and nothing polls issues, so new issues show up only after Enter on the repo line or main line. Is that intended, or should ⌘r (or the tab switch) list the issues again?

## Set aside

- **Slug in test data.** Fixtures in actions.rs and app/tui/src/client.rs still use `slug: "add-issues-12"` for the title "feat(tui): add issues", from the slug rule that 8aef2cf reverted. They are stub data and cause no failure. The server test checks the real rule (`feat-tui-add-issues-12`).
- **Commit history.** The message of fc27165 describes the `:`-dropping slug rule that 8aef2cf reverted. This is history text, not code.
- **"issue note" undefined.** The new **Issues tab** entry in `GLOSSARY.md` uses "the issue note", which the glossary does not define. The concept predates this change, so the define-it rule in `AGENTS.md` does not apply.
- **No name prompt on `t`.** `t` creates the worktree without asking for a name, while Desktop asks with the slug filled in. The requirements say `t` creates it, so this matches them.
- **Slug rule.** The final diff leaves `slug` unchanged (first 4 lowercase words, then `-{number}`). The list route reuses it, and Desktop (app/core/dashboard/dashboard.html) is untouched. This meets the requirement.
- **Responsiveness and GitHub access.** `ListIssues` runs on its own thread through `spawn_action`, and the server serves each connection on its own thread. Only `jam-factory-server` runs `gh`. Both requirements are met.

## Verification

- Commit reviewed: 8aef2cf (range 0242e9c..8aef2cf), in a temporary worktree that I have since removed. The user's working tree is clean.
- `cargo fmt --all -- --check`: clean.
- `cargo clippy -p jam-board -p jam-board-core --all-targets -- -D warnings`: clean.
- `cargo test --no-fail-fast -p jam-board -p jam-board-core`:
  - jam-board lib: 318 of 319 passed, not counting my probe. The probe passed too.
  - jam-board-core: 373 passed, plus 53 server, 12 version_script and 16 agent_state_hook tests.
- The one failure, `poll::tests::a_poll_sends_the_agent_states`, comes from my test setup, not the change. The test creates its worktree under `CARGO_MANIFEST_DIR`, which sat under `/tmp/` in my review worktree, and `TEMP_FOLDERS` filters out `/tmp/` paths. In the normal checkout it should pass.
- I did not run the dashboard Node tests, because no dashboard file changed.
