# Deferred: session-20261222-1812-9e5df42

### E1: The README paragraph on sessions without a template leaves out the PRs tab
- round: 1 (F1)
- location: README.md:312
- issue: none

The old sentence covered every way to create a session without a `rexTemplate`. The new one covers only `r`, `c` and Enter on a worktree. A reader cannot tell that, on the PRs tab, `r` creates a session with only the review tab and `c` creates a single shell. The later sentence "A review still starts its extra review tab" now holds only with a template, but it does not say so.

**Suggested fix:** Name the PRs tab keys in the first sentence: `r` there creates the review-only session, and `c` there creates a single shell. Start the later sentence with "With a template, a review still starts its extra review tab".

### E2: Enter fails on a session with no tabs when the branch's last segment starts with `-`
- round: 1 (F2)
- location: app/tui/src/rex.rs:460
- issue: none

`add_shell` passes the last branch segment to `rex window new` as a positional argument. For a branch such as `me/-foo`, Rex reads the segment as a flag and stops with `unknown shorthand flag: 'f' in -foo`. Enter then shows an error and does not switch to the session. This needs both a rare branch name and a session with no tabs. `create_session` in the same file sends the label as JSON and does not have this problem.

**Suggested fix:** Call the Rex API method `session.new_window` through `call_in_session`, with `window_label` and the same shell `layout` that `create_session` builds.

### E3: What should the user see when only `~/.zshrc` puts `claude` on the `PATH`?
- round: 1 (Q1)
- location: app/tui/src/rex.rs
- issue: none

`rex new` and `rex run` use the login shell's environment and skip the interactive configuration, so Rex does not find `claude`. The TUI reports no error. jam:requirements-reviewer saw the tab stay open with `command not found` for a missing program.

**Suggested fix:** None given. Rex has an `--interactive` flag that also reads `~/.zshrc`.

### E4: Should Enter on a session with no tabs rebuild the template layout when the repo has a `rexTemplate`?
- round: 1 (Q2)
- location: app/tui/src/rex.rs
- issue: none

Today it adds one shell, as the README says.

**Suggested fix:** None given.

### E5: Should the Claude and review tabs have the same name in new and existing sessions?
- round: 1 (Q3)
- location: app/tui/src/rex.rs
- issue: none

`rex new --window` labels the tab. `rex run --label` labels only the block, so Rex names that tab `Window <id>`. The `rex run` behaviour predates the change.

**Suggested fix:** None given.

### E6: Is it fine that the footer cuts off more keys on a narrow terminal?
- round: 1 (Q4)
- location: app/tui/src/ui.rs
- issue: none

The new `claude: c` entry makes the key list 12 columns longer. The footer already cut off the keys at the right end before the change.

**Suggested fix:** None given.
