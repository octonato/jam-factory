# Tasks: pr-under-review-indicator

### T1: Implement persistent submitted-review activity tracking
- source: plan task 1
- status: done
- commit: .@be3753f

Work in app/core/src/server/watch.rs and submit.rs/api.rs as needed, with Rust tests in those modules and app/core/tests/server.rs/refresh.rs where API fixtures need updates. Keep existing unreviewed commit notifications. Extend persisted watches with backward-compatible submitted-review and acknowledged activity baselines. Discover posted rounds from submitted.md in live AND archived sessions; prefer latest posted timestamp across sessions/rounds, never treat an unsubmitted session as reviewed. Ensure newly posted reviews acknowledge activity promptly and survive restart; retain enough head/time identity to avoid treating the submission itself as new activity or a branch refresh as an acknowledgement. Watch new PR discussion comments, inline comments and review comments using existing Runner/gh patterns and complete pagination; failed polls preserve known state. Dismiss acknowledges current head and comments, later activity re-notifies. Do not equate unrelated updatedAt changes with comments. Preserve watch lifecycle for closed PRs/removed worktrees and safe branch association. API contract: GET api/notifications keeps notifications: [{repo,number,worktree,head}] for red activity and adds reviewed: [{repo,number,worktree}] for all successfully reviewed live watched PRs (including those also red). Existing red-only clients can ignore reviewed. Add meaningful tests proving archive/restart, legacy file load, submit-green / commit-red / dismiss-green / later-comment-red / resubmit-green, comment-only updates on current branch head, failed polling, and refresh leaving submitted-review activity outstanding. Build using cargo build --locked --all-targets; run Rust tests cargo test --locked --all-targets and cargo fmt --all -- --check and cargo clippy --all-targets --locked -- -D warnings from app. Keep changes scoped; never commit.

### T2: Display persistent green and red review dots
- source: plan task 2
- status: done
- commit: .@4901197

Update app/core/dashboard/dashboard.html and dashboard.test.cjs and GLOSSARY.md. Consume the reviewed array added to GET api/notifications by Task 1 alongside existing notifications. A PR with a submitted review shows a matching green dot on its PR row and worktree card when no notification; a red dot takes precedence when outstanding activity exists, and the red card action remains dismissible via click and x. No green dot on never-submitted PRs. Repo tiles aggregate outstanding red only. Dismissal removes only red state and immediately restores green; successful submission refreshes review status so green appears promptly. Failed/invalid loads retain known valid state. Dot titles and keyboard help cover new commits or comments. Update definitions of Watch and Notification dot in GLOSSARY.md to include reviewed state, archiving, and comment activity. Add dashboard regressions for green/no-review/red priority/dismiss-to-green/submission, archive-independent API status, repo counts and malformed/failed polling. Use existing CSS/icons with a green modifier, no new visual system. Run node --test core/dashboard/dashboard.test.cjs and cargo build --locked --all-targets, cargo fmt --all -- --check, cargo clippy --all-targets --locked -- -D warnings from app; ensure API fixture compatibility. Never commit.

### T3: Preserve the comment baseline at submission
- source: round 1 F1
- status: done
- commit: .@1a4d55b

Fix round 1 F1 at app/core/src/server/watch.rs:532. The first complete activity poll puts every comment sharing the submission timestamp into acknowledged IDs, hiding comments posted after the review within that second. Scenario: review 7 at 18:02:11.100 followed by discussion comment 8 at 18:02:11.700 before the first poll; both API timestamps are 18:02:11Z. Preserve IDs of activity already present when submitting and acknowledge the submitted review itself. Do not extend the baseline to additional IDs merely because their timestamps share the submission second. Add regression coverage for a later same-second comment arriving before the first poll and surviving restart; retain no-false-notification behavior for own submission and preexisting comments. Update submission persistence/integration as needed while preserving legacy records and safe failed-poll/submission behavior. Run build, relevant Rust/dashboard tests, formatter and clippy. Do only F1, not the separate legacy dismissed-head F2. Never commit.

### T4: Preserve dismissed commits when recovering a legacy submission
- source: round 1 F2
- status: done
- commit: .@8ed667f

Fix round 1 F2 at app/core/src/server/watch.rs:725 (apply_submission and legacy review head resolution). A persisted pre-change watch with head=ccc and dismissed=ccc and an older submitted review of bbb loses its acknowledged dismissal when the existing submission is imported. The imported review head becomes the acknowledgment; notifications compare bbb != ccc and revive red without new activity. Preserve the existing dismissed commit when importing a watch's first historical submission. Recover the reviewed commit into the submission separately, keeping dismissal as acknowledgment until a subsequent submission or dismissal replaces it. Add regressions with legacy records both with and without a stored review head, proving green through scan/poll/restart, red on a newer commit, and green when a genuinely new review is submitted. Run build, relevant Rust/dashboard tests, formatter and clippy. Do only F2. Never commit.
