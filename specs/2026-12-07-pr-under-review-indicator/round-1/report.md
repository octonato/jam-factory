# Verify: d050e76a70ca8a86d5f2f3e4cb33857294bef0d7..49011977cab2bd625db5ff90c932f395177c3d83

- target: d050e76a70ca8a86d5f2f3e4cb33857294bef0d7..49011977cab2bd625db5ff90c932f395177c3d83
- repo: /Users/renato/Sources/octonato/jam-factory/pr-under-review-indicator
- branch: octonato/pr-under-review-indicator
- head: 4901197
- pr: none
- run: factory:octonato/jam-factory/session-20261207-1824-d050e76/round-1/

## Reviewers

- jam:independent-reviewer: 1398 changed lines
- superpowers:requesting-code-review: 1398 changed lines

## Findings

### F1: The first poll silently acknowledges later comments from the submission second

- severity: **should-fix**
- location: app/core/src/server/watch.rs:532
- source: **superpowers:requesting-code-review**

The first complete activity poll puts every comment sharing the submission timestamp into the acknowledged IDs. A comment posted after the review but within that same timestamp is therefore treated as acknowledged, so the reviewer keeps seeing green despite new activity. The acknowledged IDs are saved and survive restart.

**Evidence:** Submit review 7 on head `bbb` at `18:02:11.100`, then receive discussion comment 8 at `18:02:11.700` before the first complete poll, with both API timestamps represented as `18:02:11Z`. `apply_submission` creates a cutoff with no IDs at watch.rs:726; the poll then acknowledges both `discussion:8` and `review:7` at watch.rs:532. With no newer head or later timestamp, `comments_after` at watch.rs:656 returns false, and `notifications()` stays empty. The same-second test at watch.rs:1404 covers an already established dismissal baseline rather than the first submission poll.

**Suggested fix:** Preserve the IDs of activity already present when submitting, and acknowledge the submitted review itself. Do not extend that baseline to additional IDs merely because their timestamps share the submission second. Add a regression for a later same-second comment arriving before the first poll, including restart.

### F2: Importing a legacy submission revives an already dismissed commit notification

- severity: **should-fix**
- location: watch.rs:725
- source: **jam:independent-reviewer**

Importing an existing submitted review replaces the commit acknowledgment without preserving a legacy watch's dismissed head. After the reviewed commit is recovered, the submitted-review notification path ignores `dismissed` and reports those already acknowledged commits again. This affects users upgrading with a submitted review followed by a dismissed commit notification.

**Evidence:** Start with a pre-change watch whose `head` and `dismissed` are both `ccc`, plus an existing submission record for review 7 of `bbb` without a recorded head. Scanning imports that record at watch.rs:430 and sets `acknowledged_head` to `None` at watch.rs:725. The next complete poll resolves review 7 to `bbb` and assigns that acknowledgment at watch.rs:522; `notifications()` then compares `bbb != ccc` at watch.rs:159, bypassing the persisted `dismissed = ccc`. The dot turns red although no new commits or comments arrived. The legacy recovery test at watch.rs:1520 omits an existing dismissal, so it does not cover this migration.

**Suggested fix:** Preserve the existing dismissed commit when importing a watch's first historical submission. Recover the reviewed commit into the submission separately, and keep the dismissal as the acknowledgment until a subsequent submission or dismissal replaces it. Add a migration regression with a legacy dismissed head newer than the imported review.

## Dropped

## Open questions
