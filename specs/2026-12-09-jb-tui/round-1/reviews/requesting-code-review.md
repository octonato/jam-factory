## Review: jam-board-tui (40ab1c2..ed603af, 7 commits)

I reviewed every changed file in one pass. In `app/`, `cargo test --workspace --exclude jam-board --locked --all-targets` passes, `cargo fmt --check` is clean, and `cargo clippy --workspace --exclude jam-board --all-targets --locked -- -D warnings` is clean.

I wrote two probe tests in a throwaway worktree (since removed; this checkout is still clean). They confirm findings 1 and 2.

### Strengths

- **Clean split.** `board.rs` (rows and pane split), `app.rs` (keys and selection), `poll.rs` (polling), `run.rs` (terminal) and `actions.rs`/`rex.rs` are each pure and unit-tested. Stub `Api` and `Runner` traits keep the tests real without a server.
- **Old state still loads.** `Watch.own` uses `#[serde(default, skip_serializing_if = ...)]`. `a_watches_file_without_own_loads_as_review_watches` shows an older watches file loading with its old behaviour. Own watches are kept out of `notifications()` and `reviewed()`, so the desktop bell is unchanged.
- **Own-PR marks follow the spec.** The baseline is set when the PR is first seen, the user's own records are skipped, and commits are ignored. Tests cover each of these and dismissal.
- **Errors keep the last data.** `Poller` keeps the last good reply of each call, and its tests cover the server going down and coming back.
- **The terminal is restored** on quit, on error and on panic (the panic hook runs even with `panic = "abort"`). Lazygit leaves and re-enters cleanly.
- **The `jb` link code moved to `app/core/src/link.rs`** with its test, and `jb` keeps working.
- **The Rex calls match the installed Rex CLI.** I checked `session.create`, `client.list` and `session.select` with `rex api describe`.

### Issues

#### Critical (must-fix)
None.

#### Important (should-fix)

**1. An approval without a comment never marks my own PR.**
- Where: `app/core/src/server/watch.rs:932` (932-939).
- What: `comments()` skips every submitted review with an empty body. That rule was written for review watches. Own watches now share it, so a plain "Approve" by a reviewer adds no activity and sets no mark.
- Why it matters: the spec says "someone other than me reviewed or commented". The commit message says "Reviews and comments by other people mark them". An approval is the event the PR author most needs to see.
- Evidence: a probe test fails. It polls own PR 12, scans, then polls again with `{"id":2,"submitted_at":…,"state":"APPROVED","body":"","user":{"login":"bob"}}`. `own_notifications()` returns `[]` where the expected value is the mark for PR 12. The `review_by` test helper always adds a body, so the existing tests miss this.
- Fix: when `exclude` is set (own watches), count a submitted review even when its body is empty.

**2. A failing PR listing goes to `gh` on every 5-second cycle.**
- Where: `app/tui/src/poll.rs:140` (140-142), with `app/core/src/server/prs.rs:491` (491-495).
- What: when `/api/prs/cached` returns `prs: null`, the TUI calls the live `/api/prs` in the same cycle. The server caches a listing only when it succeeds, so a repo whose listing keeps failing stays `null`. Examples: gh logged out, no GitHub remote, rate limited, or offline after a server restart. The TUI then makes the server run `gh pr list` for that repo every 5 seconds, indefinitely, and each run can block the cycle for up to 120 s.
- Why it matters: the requirement is that the 5-second refresh polls only the server. This turns it into a 5-second `gh` loop, which makes rate limiting worse.
- Evidence: a probe test passes. It sets `list_error`, runs three cycles 5 s apart, and every cycle records `cached /s/o/r/main` followed by `list /s/o/r/main`.
- Fix: also limit the empty-cache fallback with `listed_at`, or record a listing attempt per repo whether it succeeds or not.

**3. A failed key action's error disappears at the next poll, 0-5 s later.**
- Where: `app/tui/src/run.rs:174` (174-180) and `run.rs:136` (136-142).
- What: `apply()` always calls `app.set_error(snapshot.error)`. The next good snapshot therefore replaces an action error with `None`, even if the user has not pressed a key. For example, press `i` without IntelliJ installed: the red footer error can vanish within a fraction of a second, so the key appears to do nothing.
- Why it matters: the spec says a failed key action shows its error in the footer.
- Fix: keep action errors apart from poll errors, for example as an `action_error` that only a key clears. Show the action error first.

#### Minor (nit)

- **`session.list` can return `null`.** `app/tui/src/rex.rs:53` (53-55) declares `sessions: Vec<Session>`. The installed Rex schema allows `"sessions": null`. When the Rex server has no sessions, `t` fails with "Bad reply to rex api call session.list: invalid type: null". Use `Option<Vec<Session>>`.
- **Slow first draw and doubled `gh` traffic.**
  - The first cycle always lists PRs live (`poll.rs:79` (79-82)), one repo after another, before the first board appears. With several repos the TUI shows "Loading…" for many seconds, although the server cache is usually filled.
  - The server's watch thread now lists every repo every 5 minutes when `githubUser` is set (`watch.rs:364` (364-381)). The TUI's own 5-minute listing doubles those `gh pr list` calls.
  - While a listing runs, a refresh asked for after `Esc` waits behind it.
  - Option: read the cache on the first and the regular cycles, and list live only on `r` or when the cache is `null`.
- **Glossary.** `GLOSSARY.md:70`: the **Watch** entry still says "a PR being reviewed". Watches now also cover own PRs. AGENTS.md asks to update an entry when its meaning changes.
- **README.** `README.md` mentions `jam-board-tui` only in the install text (lines 132 and 140). `jb` has a usage section at `README.md:250`. A short TUI section (keys, `githubUser` required) would help users.

### Questions (design, not findings)

- **Review marks depend on review sessions.** The Reviews pane uses the existing review watches. Those exist only for `flow: review` sessions. A PR checked out in a worktree without a review session never gets a mark. Comment marks also need a submitted review or a dismissal first. Is this intended?
- **Rex labels can collide.** With `author@org/repo/<last segment>`, two Mine-pane worktrees on `x/fix` and `y/fix` share `me@o/r/fix`. `t` on the second jumps to the first one's session. The spec sets the label, so I flag it as a spec question.

### Recommendations

- Add tests for a body-less approval on an own PR, and for an action error surviving a later snapshot.
- Consider letting the TUI rely on the server's PR cache. The server already refreshes it every 5 minutes.

### Declined to judge

- **Own comments on a PR I review set the review mark.** Existing review-watch behaviour; the diff does not change it.
- **SIGTERM/SIGHUP leave the terminal in raw mode.** The spec names exits and panics. Signal handling is outside the plan.
- **A worktree whose reviewed PR merged moves to My work.** Rows without a PR have no author. The spec is silent.
- **GitHub login case.** A `githubUser` typed in a different case from the GitHub login sends my PRs to Reviews and gives no own marks. This depends on a config typo.
- **More GitHub polling for desktop-only users.** With `githubUser` set, the server now lists every repo every 5 minutes, plus 3 REST calls per own PR, even without the TUI. The design needs this.
- **`just install-board` does not update the server.** The TUI then shows no own marks until the server is reinstalled. The desktop app has the same dependency, and `just install` covers it.
- **A reopened own PR never gets marks again, and a second worktree for an already-watched PR is never watched.** Review watches behave the same way (dedup by repo and number, ended forever).

### Assessment

**Ready to merge?** With fixes.

**Reasoning:** The TUI and the server changes are well built and well tested, and they follow the spec closely. Two gaps break requirements and should be fixed first: approvals without a comment never mark my own PR, and a failing listing sends `gh` calls through the server every 5 seconds. The disappearing action error is a smaller fix.
