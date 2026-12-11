# Tasks: session-20261209-1809-c083cf1

### T1: Own-PR watches in the server
- source: plan task 1
- status: done
- commit: .@4655e85

See `### Task 1: Own-PR watches in the server` in `plan.md` for the full text, the Global Constraints and the Review Focus. Implement it as written: `Watch.own`, `OwnNotification`, `Watches::own_notifications`, own-PR registration in `poll_main`, `comments(.., exclude)`, the `own` field of `GET /api/notifications`, and the eight tests it lists.

### T2: TUI crate, API types and HTTP client
- source: plan task 2
- status: done
- commit: .@1e54cd8

See `### Task 2: TUI crate, API types and HTTP client` in `plan.md` for the full text. Create the `app/tui` crate (`jam-board-tui`), `model.rs`, `client.rs` with the `Api` trait and `Client`, a temporary `main.rs` marked with a FIXME, and the seven client tests against a stub server.

### T3: Board building
- source: plan task 3
- status: done
- commit: .@2ca6478

See `### Task 3: Board building` in `plan.md` for the full text. Create `board.rs` with `Row`, `Board` and `build`, and the seven tests it lists.

### T4: App state, keys and selection
- source: plan task 4
- status: done
- commit: .@6b9e65c

See `### Task 4: App state, keys and selection` in `plan.md` for the full text. Create `app.rs` with `Pane`, `Action` and `App`, following its rules for focus, selection, row keys, dismiss and the quit dialog, and the eleven tests it lists.

### T5: Rendering
- source: plan task 5
- status: done
- commit: .@645e0ac

See `### Task 5: Rendering` in `plan.md` for the full text. Create `ui.rs` with `draw`, following the layout and texts it gives, and the six `TestBackend` tests it lists.

### T6: Poller and key actions
- source: plan task 6
- status: done
- commit: .@f1c37ce

See `### Task 6: Poller and key actions` in `plan.md` for the full text. Move `jb`'s link code to `app/core/src/link.rs` as `open_link`, and create `runner.rs`, `rex.rs`, `poll.rs` and `actions.rs` with the interfaces, the Rex call sequence and the tests it lists.

### T7: Event loop, binary, install and docs
- source: plan task 7
- status: done
- commit: .@ed603af

See `### Task 7: Event loop, binary, install and docs` in `plan.md` for the full text. Add the config check and `run.rs` with the event loop, the poll thread, lazygit suspension and the panic hook. Replace the temporary `main.rs`, extend `deploy-board`, and update the README and `GLOSSARY.md`.

### T8: An approval without a body never marks my own PR
- source: round 1 F1
- status: done
- commit: .@5ca5f73

Problem: the own watch reuses `comments()`, which skips every submitted review with an empty body (`app/core/src/server/watch.rs:933` (933-939)). A plain "Approve" click has an empty body, so it adds no activity and sets no action mark. The spec says the own-PR mark is set when someone other than the GitHub user posts a review or a comment. The glossary entry says the mark means "someone else reviewed or commented".

Evidence: a probe test polls own PR 12 with alice's earlier comment, scans, then polls again with `{"id":9,"state":"APPROVED","submitted_at":"2026-12-05T18:03:00Z","body":"","user":{"login":"alice"}}` on the reviews page. `own_notifications()` returns `[]` instead of the mark of PR 12. The `review_by` test helper always sends `"body": "Findings"`, so the existing tests miss this.

Location: `app/core/src/server/watch.rs:933`.

Suggested fix: for own watches (when `exclude` is set), count a submitted review even when its body is empty. Keep the body rule for review watches. Add a test with a body-less approval on an own PR, and keep the test that the user's own approval never marks it.

### T9: A failing PR listing runs `gh pr list` every 5 seconds
- source: round 1 F2
- status: done
- commit: .@9f58a3e

Problem: when `/api/prs/cached` returns `prs: null`, `prs()` calls the live `/api/prs` in the same cycle (`app/tui/src/poll.rs:140` (140-142)). `listed_at` does not limit this fallback. The server caches a listing only on success (`app/core/src/server/prs.rs:495`), so a repo whose listing keeps failing stays `null`. The server then runs `gh pr list` for that repo every 5 seconds for as long as the TUI runs. Triggers: gh is logged out, the machine is offline at start, GitHub rate-limits, or the repo has no GitHub remote. The spec says only `/api/prs` makes the server call `gh`, at start, every 5 minutes, on `r` and when a repo's cache is `null`; the 5-second polls must only reach the server.

Evidence: a probe test sets `list_error` and runs cycles at +5 s, +10 s and +15 s. Each cycle made the calls `["repos", "cached /s/o/r/main", "list /s/o/r/main", "marks"]`.

Location: `app/tui/src/poll.rs:140`.

Suggested fix: record a listing attempt per repo, whether it succeeds or not. Fall back to `/api/prs` on a `null` cache only when that repo has no attempt within the last `PRS_EVERY` (the first cycle, `r` and the 5-minute timer still list as today). Add a test where the listing fails and later cycles read only the cache until `PRS_EVERY` passes.

### T10: A key action's error disappears at the next snapshot
- source: round 1 F3
- status: done
- commit: .@35e4186

Problem: `apply()` always calls `app.set_error(snapshot.error)` (`app/tui/src/run.rs:174`). A good snapshot carries `None`, so it erases the error of a failed `z`, `i`, `t`, `j`, `Esc` or `g` (the drain loops at `run.rs:136` (136-142)). The poll thread sends a snapshot every 5 seconds, whenever the key was pressed, so the error lasts 0 to 5 seconds. A user who presses `i` without IntelliJ may see only a flash. The spec says a failed key action shows its error in the footer, and the footer shows the last error until the next key press or until the cause clears.

Evidence: a probe calls `set_error(Some("Cannot run zed"))`, then `apply(Snapshot { board: Some(Board::default()), error: None })`. `app.error()` is `None` afterwards.

Location: `app/tui/src/run.rs:174`.

Suggested fix: keep action errors apart from poll errors, for example in an action error that only a key press clears, while the poll error follows each snapshot. The footer shows the action error first, else the poll error. Add a test where an action error survives a later good snapshot and a key press clears it.
