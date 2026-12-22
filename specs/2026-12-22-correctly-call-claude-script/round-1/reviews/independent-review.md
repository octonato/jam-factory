**Verdict: READY TO PUSH**

The change does what was asked. It fixes the cause of the two tabs: the old code always created a shell session first, then added the review tab. I found one nit.

## Findings

1. `nit` — `README.md:312`: the new text leaves out the PRs tab. The old sentence covered every way to create a session without a `rexTemplate`. The new one covers only `r`, `c` and Enter on a worktree. A reader who presses `r` or `c` on the PRs tab is not told that `r` creates only the review tab and `c` creates a single shell. The help page does describe both keys.

## Questions

1. What should the user see when `claude` is not on the `PATH` of the login shell, for example because only `~/.zshrc` sets it? `rex new` still returns a session ID, so the TUI reports no error. The command tab is now the only tab, so no shell tab is left beside it. I did not observe what the tab shows after the command fails. The request asks for the login shell's `PATH`, and `rex run` has the same limit, so this is not a finding.

## Verification

Target: `2142c49..5e9d31e`, one commit. I reviewed `5e9d31e`. The platform was the Linux VM with Rex 1.0.1, not the Mac.

**Tests and lint**

- `cargo test --lib` in the checkout, with a scratch target folder: 350 passed.
- `cargo test --no-fail-fast` in a throwaway worktree: the binary tests (2) and `agent_state_hook` tests (16) passed. The library run had 349 passes and 1 failure, `poll::tests::a_poll_sends_the_agent_states`. That test needs a checkout outside the temp folders, and the worktree was under `/tmp`. It passes in the checkout, and the diff does not touch `poll.rs`.
- `cargo clippy --all-targets -- -D warnings` and `cargo fmt --check` on the TUI crate: clean.

**Real Rex**

I ran the argument lists that the code builds against my own Rex server, on a private socket. Its login shell was zsh. Only `.zprofile` put `~/.local/bin` on the `PATH`, and a fake `claude` script was there.

- `rex new … -- claude /jam:review` made one window. It ran `~/.local/bin/claude` in the worktree, with a space in the path.
- `rex new … -- claude` and `rex run … -- claude` found the same script.
- After the command exited, the session survived. `rex session inspect --json` then had no `windows` key, which `InspectedSession` reads as no tabs.
- `rex window new feat -s … -c … --json` added one shell window to that empty session. `rex run` also worked on an emptied session.

**Mutations, in the throwaway worktree**

- `has_tabs` always true: 2 tests in `app/tui/src/rex.rs` failed, as they should.
- `c` ignores the `rexTemplate`: 2 tests failed, one in `app/tui/src/actions.rs` and one in `rex.rs`, as they should.

**Test integrity**

- `run_in_session_creates_a_missing_session_first` was replaced, because it asserted the old two-tab behaviour. The new test checks the full call list.
- The footer test is wider (220 to 240 columns) because the key list grew.
- The other changed tests add the new inspect call. None is weaker.

**Scope and project rules**

- All six changed files belong to the task.
- The change adds no new domain term, so `AGENTS.md` asks for no `GLOSSARY.md` entry.

**Not verified**

- Switching the Rex app to the session (`session.select`), which needs a connected app. The diff does not change that call.
- A `rexTemplate` session on a real Rex server. Only the stubbed tests cover it.
