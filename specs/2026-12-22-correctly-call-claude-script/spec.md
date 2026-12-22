# Spec: start Claude in one Rex tab

## Goal

In Jam Board TUI, `r` opens one tab when it creates a Rex session. Today it opens two: a shell and the review. A new key, `c`, starts Claude in a worktree the same way.

The original request was to make `r` run the user's `claude` wrapper. The wrapper is now an executable at `~/.local/bin/claude` on the user's Mac. Jam Board needs no change for that part.

## Behaviour

### `r` and `c` on a worktree row

`r` runs `claude /jam:review` in a tab labelled `review`. `c` runs `claude` in a tab labelled `claude`.

| Rex session of the worktree | What the key does |
|---|---|
| Missing, repo without `rexTemplate` | Creates the session. Its only tab runs the command. |
| Missing, repo with `rexTemplate` | Creates the session from the template, then adds the tab, as `r` does today. |
| Exists | Adds the tab, as `r` does today. |

In each case, Jam Board then selects the session in the Rex app.

`r` on the PRs tab follows the same table after it checks out the PR. `c` on the PRs tab still checks out the PR and opens its Rex session.

### Enter on a session with no tabs

A Rex session survives when its last command exits, and then holds no tabs. When the user exits Claude, a session that `r` or `c` created is in that state.

Opening such a session adds a shell tab in the worktree, labelled with the branch, before it selects the session. This covers Enter on a worktree row and `c` on the PRs tab. A session with tabs opens as it does today.

## Design

- Create the one-tab session with `rex new {label} --window {tab} --cwd {worktree} --json -- {command}`. It returns the `session_id`.
- Never start the command through `session.create`. That API skips the login shell, so `PATH` lacks `~/.local/bin`. `rex new` and `rex run` both use the login shell.
- Detect a session with no tabs with `rex session inspect {id} --json`. Its reply has no `windows` field.
- Add the shell tab with `rex window new {branch} -s {id} -c {worktree} --json`.
- Add an action for `c`, next to `Action::Review`.

## Documentation

- `help.rs`: add `c` to **Worktree row**, and correct the text of `r`. Update the line count in its test.
- `README.md`, **Rex session templates**: say that without a template, `r` and `c` create a session whose only tab runs Claude.

## Non-goals

- IntelliJ Air and the wrapper script.
- `rexTemplate` layouts.
- The `PATH` of template commands. They go through `session.create`, so they skip the login shell, although the README says otherwise.

## Checks

- Unit tests in `rex.rs` cover the exact `rex` calls for: a new session, an existing session, a template session, and opening a session with and without tabs.
- Unit tests in `actions.rs` and `app.rs` cover `c` on a worktree row, and `r` on both a worktree row and the PRs tab.
- The build, the tests and the formatter check pass.
- By hand on the Mac: `r` and `c` on a worktree with no session each open one tab. After Claude exits, Enter opens a shell.

## Assumptions

- `c` on an existing session adds a new `claude` tab, even when one is already open. `r` works the same way.
- `c` works on worktree rows only, not on a repo's main line.
- An empty session gets a plain shell, even when the repo has a `rexTemplate`.
