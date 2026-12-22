# Tasks: session-20261222-1812-9e5df42

### T1: Start Claude in one Rex tab with `r` and `c`
- source: plan task 1
- status: done
- commit: .@5e9d31e

Read `spec.md` first. It holds the behaviour, the `rex` commands to use and the non-goals.

**Files**

- `app/tui/src/rex.rs`
- `app/tui/src/actions.rs`
- `app/tui/src/app.rs`
- `app/tui/src/help.rs`
- `README.md`

**Changes**

1. `rex.rs`, `run_in_session`: when the session is missing and the repo has no `rexTemplate`, create it with `rex new {label} --window {tab} --cwd {worktree} --json -- {command}`. Read `session_id` from the reply, then select the session. Do not call `rex run` in this case. Keep the current path for an existing session and for a template session, including the template's final focus and its partial failure errors.
2. `rex.rs`, `open_session`: when the session exists, run `rex session inspect {id} --json`. When the reply has no `windows`, or an empty list, run `rex window new {branch} -s {id} -c {worktree} --json` before selecting the session. `{branch}` is `SessionContext::window`. Do not inspect a session that this call just created.
3. `app.rs`: add an action that runs `claude` in the Rex session of a row, next to `Action::Review`. Bind it to `c` in `row_action`. Leave `c` on the PRs tab unchanged.
4. `actions.rs`: run the new action with the command `["claude"]` and the tab label `claude`.
5. `help.rs`: add `c` to the **Worktree row** section. Correct the text of `r`, which adds a tab to an existing session or creates the session. Update the count in `line_count_holds_titles_keys_and_blank_lines`.
6. `README.md`, **Rex session templates**: say that without `rexTemplate`, `r` and `c` create a session whose only tab runs Claude, and Enter creates one with a single shell. Say that `c` adds its tab after a template, as a review does. Say that opening a session with no tabs adds a shell.

**Tests**

- `rex.rs`: the exact `rex` calls of `run_in_session` for a missing session without a template, an existing session and a template session. The exact calls of `open_session` for a session with windows, without a `windows` field, and just created. A failing `rex new`, `rex session inspect` and `rex window new` each give an error that names the command.
- `actions.rs`: the new action on a row. Update the tests of `Review` and `Checkout` with `review`, which now create the session with `rex new`.
- `app.rs`: `c` on a worktree row gives the new action. `c` on the PRs tab still gives `Checkout`.

Run the build, the tests, clippy and the formatter check that `app/justfile` defines.
