# Verify: 2142c49..HEAD

- target: 2142c49..HEAD
- repo: /Users/renato/Sources/octonato/jam-factory/correctly-call-claude-script
- branch: octonato/correctly-call-claude-script
- head: 5e9d31e
- pr: none
- run: factory:octonato/jam-factory/correctly-call-claude-script/session-20261222-1812-9e5df42/round-1/

## Reviewers

- jam:independent-reviewer: 533 changed lines
- jam:requirements-reviewer: 533 changed lines

## Findings

### F1: The README paragraph on sessions without a template leaves out the PRs tab
- severity: **nit**
- location: README.md:312
- source: **jam:independent-reviewer, jam:requirements-reviewer**

The old sentence covered every way to create a session without a `rexTemplate`. The new one covers only `r`, `c` and Enter on a worktree. A reader cannot tell that, on the PRs tab, `r` creates a session with only the review tab and `c` creates a single shell. The later sentence "A review still starts its extra review tab" now holds only with a template, but it does not say so.

**Suggested fix:** Name the PRs tab keys in the first sentence: `r` there creates the review-only session, and `c` there creates a single shell. Start the later sentence with "With a template, a review still starts its extra review tab".

### F2: Enter fails on a session with no tabs when the branch's last segment starts with `-`
- severity: **nit**
- location: app/tui/src/rex.rs:460
- source: **jam:requirements-reviewer**

`add_shell` passes the last branch segment to `rex window new` as a positional argument. For a branch such as `me/-foo`, Rex reads the segment as a flag and stops with `unknown shorthand flag: 'f' in -foo`. Enter then shows an error and does not switch to the session. This needs both a rare branch name and a session with no tabs. `create_session` in the same file sends the label as JSON and does not have this problem.

**Suggested fix:** Call the Rex API method `session.new_window` through `call_in_session`, with `window_label` and the same shell `layout` that `create_session` builds.

## Dropped

## Open questions

- Q1: What should the user see when only `~/.zshrc` puts `claude` on the `PATH`? `rex new` and `rex run` use the login shell's environment and skip the interactive configuration, so Rex does not find `claude`. The TUI reports no error. jam:requirements-reviewer saw the tab stay open with `command not found` for a missing program. Rex has an `--interactive` flag that also reads `~/.zshrc`.
- Q2: Should Enter on a session with no tabs rebuild the template layout when the repo has a `rexTemplate`? Today it adds one shell, as the README says.
- Q3: Should the Claude and review tabs have the same name in new and existing sessions? `rex new --window` labels the tab. `rex run --label` labels only the block, so Rex names that tab `Window <id>`. The `rex run` behaviour predates the change.
- Q4: Is it fine that the footer cuts off more keys on a narrow terminal? The new `claude: c` entry makes the key list 12 columns longer. The footer already cut off the keys at the right end before the change.
