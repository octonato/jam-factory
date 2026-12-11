NEEDS WORK

## Findings

1. **should-fix**: `app/core/src/server/watch.rs:933`, reached from the new own-watch path at `watch.rs:569` (569-578). An approval without a body never sets the action mark on my own PR.
   - The own watch reuses `comments()`, which skips every review with an empty body. A plain "Approve" click has an empty body.
   - The problem statement says the mark is set when someone else "reviewed or commented". The module doc (`watch.rs:16`) and the `Action mark` entry in `GLOSSARY.md` make the same promise.
   - No test covers a review without a body. The `review_by` helper always sends `"body": "Findings"`.
   - Evidence: I added a probe test in a throwaway worktree. It polls own PR 12 with alice's earlier comment, scans, then polls again with this record on the reviews page: `{"id":9,"state":"APPROVED","submitted_at":"2026-12-05T18:03:00Z","body":"","user":{"login":"alice"}}`. `own_notifications()` returned `[]`. The expected result is the mark of PR 12.

2. **should-fix**: `app/tui/src/poll.rs:140`. When a repo's first PR listing fails, every 5-second cycle makes the server run `gh pr list` again.
   - A failed `/api/prs` call leaves the server cache at `null`, because `app/core/src/server/prs.rs:495` stores only on success. The fallback at `poll.rs:140` then calls `/api/prs` on every cycle, and `listed_at` does not limit it.
   - Triggers: gh is logged out, the machine is offline at start, GitHub rate-limits, or the repo has no GitHub remote. In each case the server runs `gh pr list` every 5 seconds for as long as the TUI runs.
   - The requirement says the 5-second refresh polls only the server. GitHub listings belong to the start, the 5-minute timer and `r`.
   - Evidence: a probe test in the throwaway worktree sets `list_error`. The cycles at +5 s, +10 s and +15 s each made the calls `["repos", "cached /s/o/r/main", "list /s/o/r/main", "marks"]`. The probe passed, which confirms the behaviour.

3. **should-fix**: `app/tui/src/run.rs:174`, with the drain loops at `run.rs:136` (136-142). A key-action error disappears at the next snapshot, after 0 to 5 seconds.
   - `apply` always calls `app.set_error(snapshot.error)`. A good snapshot carries `None`, so it erases the error of a failed `z`, `i`, `t`, `j`, `Esc` or `g`.
   - The poll thread sends a snapshot every 5 seconds, whenever the key was pressed. If a snapshot arrives 250 ms after the failure, the user sees only a flash and never learns why Zed did not open.
   - The requirement says a failed key action shows its error in the footer.
   - Evidence: a probe test in the throwaway worktree calls `set_error(Some("Cannot run zed"))`, then `apply(Snapshot { board: Some(Board::default()), error: None })`. `app.error()` was `None` afterwards.

4. **nit**: `run.rs:65`. No test covers the terminal restore on panic. I removed `let _ = leave();` from the panic hook, and all 57 TUI tests still passed. The code is short and correct as read. A TTY test is hard, so I only flag the gap.

5. **nit**: `watch.rs:229`. No test covers the `on_branch` filter of `own_notifications`. I removed the filter, and all 46 watch tests still passed. The TUI matches marks by worktree and PR number, so users would barely notice.

6. **nit**: `app/tui/src/runner.rs:21`. The doc has a typo: "Runs `program` with `args`, Returns its stdout."

## Questions

- `app/tui/src/board.rs:58` and `watch.rs:512` compare `pr.author == user` exactly, but GitHub logins ignore case. If the case of `githubUser` in the config differs from the login, all my PRs land in the Reviews pane and no own watch registers. Should the comparison ignore case?
- The first poll cycle lists every repo with `gh` before it sends any board (`poll.rs:79`, 79-96). Both panes show `Loading…` until all listings finish, even when the server already has a cache. Is that wait acceptable, or should the first board use the cache?
- The server's watch thread now lists every configured repo every 5 minutes (`watch.rs:366`). The TUI does the same, so each repo gets two `gh pr list` calls every 5 minutes. Is that intended?
- `register` and `register_own` dedupe watches by repo and PR number only (`watch.rs:533`). If a review-flow session exists on my own PR, the first watch to register wins. A review watch means my PR never gets an action mark. An own watch means the desktop loses that PR's review chip. Can a review session target my own PR?
- The panic hook restores the terminal for a panic on any thread. If the poll thread or an action thread panics, the main loop keeps drawing in a restored (non-raw) terminal and gets no new snapshots. I found no panic path today.

## Verification

- Target: `40ab1c2..ed603af` (7 commits) on `octonato/jb-tui`. I reviewed HEAD `ed603af`, which is the checkout's HEAD.
- I ran `cargo test --workspace --exclude jam-board --locked --all-targets` from `app/` on Linux. All TUI, core, store, jb, mcp and server tests pass.
- Two port tests failed once each and passed on re-run: `a_host_in_allowed_hosts_can_initialize` in `app/mcp/tests/http.rs` (connection reset) and `port_is_free_after_drop` in `app/core/tests/server.rs` (address in use). The change does not touch them.
- `cargo fmt --all -- --check` reported nothing to fix. `cargo clippy --workspace --exclude jam-board --all-targets --locked -- -D warnings` reported no warnings.
- I ran the probes and mutations in a throwaway worktree at `ed603af`, then removed it.
  - The probes back findings 1 to 3.
  - Dropping the user exclusion at `watch.rs:574` fails `the_users_own_comments_and_reviews_never_mark_an_own_watch`, so the tests catch it.
  - The mutations in findings 4 and 5 left all tests passing.
- One probe build first went to `app/target-review-probe` inside the checkout by mistake. I deleted that folder, and `git status` is clean.
- Not run: the TUI in a real terminal or against a live server, and the Rex, Zed, IntelliJ, lazygit and macOS `open` integrations. The client is tested only against a stub HTTP server. By reading the server code, I checked that the routes, the Host check, the missing-Origin rule and the reply framing match what the client sends and expects.
