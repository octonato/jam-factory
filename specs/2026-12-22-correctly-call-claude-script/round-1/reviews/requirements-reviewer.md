**Verdict: READY TO PUSH**

The change does what the requirements ask. I found two nits and nothing blocking.

## Findings

1. **nit**: `README.md:312`. The paragraph does not cover the PRs tab, and one sentence reads as a contradiction.
   - It says that without `rexTemplate`, "`r` and `c` on a worktree" create a Claude-only session and "Enter creates one with a single shell". The old text ("the TUI creates the usual single shell") covered every entry point.
   - A reader can no longer tell what `r` and `c` on the PRs tab create. In the code, `r` creates the review-only session and `c` creates a single shell.
   - "A review still starts its extra review tab" now applies only to templates, but the sentence does not say so. It follows a sentence that says the review is the only tab.
   - Fix: name the PRs tab keys in the first sentence, and start the later one with "With a template, a review still starts…".

2. **nit**: `app/tui/src/rex.rs:457 (457-467)`. `add_shell` passes the branch's last segment as a positional argument.
   - If that segment starts with `-`, Rex reads it as a flag. Git allows such a branch: `git check-ref-format --branch "me/-foo"` succeeds.
   - `rex window new -foo -s … --json` then fails with `unknown shorthand flag: 'f' in -foo`.
   - Enter on that worktree shows an error and gives no shell, but only when its session has no tabs. This is very rare.
   - `create_session` avoids the problem because it sends the label as JSON through `rex api call`.

## Questions

None.

## Set aside

- **Enter on a session with no tabs, in a repo with a `rexTemplate`**: it gives one shell, not the template layout. The requirements ask for a shell, and the README says so.
- **`claude` on the `PATH` only through `~/.zshrc`**: Rex does not find it, because `rex new` skips the interactive configuration. The requirement names the login shell's `PATH`, and the existing `rex run` path works the same way.
- **Tab labels differ**: `rex new --window review` labels the window. `rex run --label review` labels only the block, so Rex names the window `Window <id>`. The `rex run` behaviour predates the change.
- **Footer list is longer**: the keys at the right end are cut off on narrower terminals. The footer already cut them off before the change.
- **`Action::Review` and `Action::Claude` build the same `SessionContext`**: the existing `Action::Rex` arm repeats it too.

## Verification

I reviewed commit `5e9d31ee5e7ab322376b6af60bf179f3dfbf43d7`, the only commit in the range. The working tree is still clean.

**Checks**
- `cargo test --offline -p jam-board`: all pass (350 in the main suite, plus 2 and 16 in the others).
- `cargo clippy --offline -p jam-board --all-targets -- -D warnings`: clean.
- `cargo fmt --all -- --check`: clean.
- I did not run the other crates' tests or the dashboard's Node tests. The diff does not touch them.

**Real Rex.** The unit tests stub the `rex` CLI, so I ran the same command shapes by hand on Rex 1.0.1. I used a private server on its own socket, which I have since stopped. I used harmless stand-ins for `claude`.
- `rex new LABEL --window review --cwd "<path with a space>" --json -- <command>` creates one window labelled `review`. The reply holds the `session_id` that the code parses, and `session.list` returns the same label.
- After the command exits, the session is still listed. `rex session inspect --json` then has no `windows` field, which is the case `has_tabs` handles.
- `rex window new feat -s … -c … --json` adds a shell tab to that empty session and makes it active.
- `rex run -s … -c … --label claude -- <command>` adds a tab to a session that has one, in the right folder.
- `rex new … -- which claude` printed `/home/renato.guest/.local/bin/claude`, so the login shell's `PATH` reaches the command on this Linux VM.
- With a program that does not exist, the tab stays open and shows `command not found`. A missing `claude` is therefore visible to the user.

**Not verified**
- I did not run the TUI itself end to end.
- I did not test switching the macOS Rex app to the session (`session.select`). This VM has no Rex app, and the change does not alter that call.
- I did not test the `PATH` lookup on the user's Mac.
