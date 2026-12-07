# Persistent review dots Implementation Plan

> **For agentic workers:** Follow jam:take implementation and verification stages task by task.

**Goal:** Keep reviewed PRs green until unacknowledged commits or comments make them red.

**Architecture:** Extend the existing persisted PR watch with submitted-review and acknowledgement state, exposing reviewed PR identities alongside red notifications. Render the resulting state using existing dot and dismiss controls.

**Tech Stack:** Rust, serde, gh, existing inline JavaScript dashboard and Node tests.

**Spec:** spec.md in this factory session.

## Global Constraints

- Preserve existing polling cadence, lifecycle, no-submission notification behaviour and old watch files.
- Archived submissions count. Unsubmitted reviews and branch refresh do not acknowledge post-review activity.
- Failed submission or polling must not falsely acknowledge changes.
- Update domain definitions in GLOSSARY.md in the display task.

## Review Focus

- Multiple sessions/rounds for one PR: newest actual submission wins.
- Own submitted review must not immediately turn the dot red.
- Comment-only changes must notify even at the same commit, including after dismissal.
- Archived submissions and persisted dismissals survive restart and legacy watches load.
- Refresh or failed requests cannot silently acknowledge a submitted review's outstanding activity.

### Task 1: Implement persistent submitted-review activity tracking

Work in app/core/src/server/watch.rs and submit.rs/api.rs as needed, with Rust tests in those modules and app/core/tests/server.rs/refresh.rs where API fixtures need updates. Keep existing unreviewed commit notifications. Extend persisted watches with backward-compatible submitted-review and acknowledged activity baselines. Discover posted rounds from submitted.md in live AND archived sessions; prefer latest posted timestamp across sessions/rounds, never treat an unsubmitted session as reviewed. Ensure newly posted reviews acknowledge activity promptly and survive restart; retain enough head/time identity to avoid treating the submission itself as new activity or a branch refresh as an acknowledgement. Watch new PR discussion comments, inline comments and review comments using existing Runner/gh patterns and complete pagination; failed polls preserve known state. Dismiss acknowledges current head and comments, later activity re-notifies. Do not equate unrelated updatedAt changes with comments. Preserve watch lifecycle for closed PRs/removed worktrees and safe branch association. API contract: GET api/notifications keeps notifications: [{repo,number,worktree,head}] for red activity and adds reviewed: [{repo,number,worktree}] for all successfully reviewed live watched PRs (including those also red). Existing red-only clients can ignore reviewed. Add meaningful tests proving archive/restart, legacy file load, submit-green / commit-red / dismiss-green / later-comment-red / resubmit-green, comment-only updates on current branch head, failed polling, and refresh leaving submitted-review activity outstanding. Build using cargo build --locked --all-targets; run Rust tests cargo test --locked --all-targets and cargo fmt --all -- --check and cargo clippy --all-targets --locked -- -D warnings from app. Keep changes scoped; never commit.

- [ ] Add failing regression tests for the specified state transitions and recovery cases.
- [ ] Run targeted Rust tests and confirm missing behaviour.
- [ ] Extend registration, persistence, activity polling, submission integration and API as above.
- [ ] Run the Rust build, tests, formatter and clippy; resolve failures.

### Task 2: Display persistent green and red review dots

Update app/core/dashboard/dashboard.html and dashboard.test.cjs and GLOSSARY.md. Consume the reviewed array added to GET api/notifications by Task 1 alongside existing notifications. A PR with a submitted review shows a matching green dot on its PR row and worktree card when no notification; a red dot takes precedence when outstanding activity exists, and the red card action remains dismissible via click and x. No green dot on never-submitted PRs. Repo tiles aggregate outstanding red only. Dismissal removes only red state and immediately restores green; successful submission refreshes review status so green appears promptly. Failed/invalid loads retain known valid state. Dot titles and keyboard help cover new commits or comments. Update definitions of Watch and Notification dot in GLOSSARY.md to include reviewed state, archiving, and comment activity. Add dashboard regressions for green/no-review/red priority/dismiss-to-green/submission, archive-independent API status, repo counts and malformed/failed polling. Use existing CSS/icons with a green modifier, no new visual system. Run node --test core/dashboard/dashboard.test.cjs and cargo build --locked --all-targets, cargo fmt --all -- --check, cargo clippy --all-targets --locked -- -D warnings from app; ensure API fixture compatibility. Never commit.

- [ ] Add dashboard regression cases for each dot state and transition.
- [ ] Run dashboard tests and confirm missing display behaviour.
- [ ] Implement reviewed-state rendering, refresh and copy changes; update glossary.
- [ ] Run dashboard tests and Rust build/formatter/clippy checks.
