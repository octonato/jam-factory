### Strengths

- Submitted state comes from actual submission records and survives session archival.
- Red activity correctly takes precedence over green status.
- Failed or malformed polls preserve previously valid activity state.

### Issues

#### Critical (must-fix)

None.

#### Important (should-fix)

1. **The first poll silently acknowledges comments posted after submission within the same second.**

   File: `app/core/src/server/watch.rs:532`

   `apply_submission` establishes a timestamp cutoff with no IDs. The first complete poll then adds **every** comment at that timestamp to the acknowledged IDs.

   Concrete scenario: review #7 is submitted at `18:02:11.100`; another user posts comment #8 at `18:02:11.700`, before the first activity poll. Both REST timestamps are `18:02:11Z`. The poll acknowledges comment #8, so `comments_after` returns false and the dot stays green despite subsequent activity. This acknowledgement persists across restart.

   Preserve a baseline representing activity already present at submission, plus the submitted review itself. Do not acknowledge additional IDs merely because their timestamps share the submission second.

   The collection tests use comments at a later timestamp; the same-second test covers dismissal rather than submission, leaving this case uncovered.

#### Minor (nit)

None.

### Recommendations

Add a regression test that submits a review, introduces a same-second comment before the first complete poll, and verifies red status before and after restart.

### Declined to judge

- Comment edits without a newly created comment: outside the stated new-comment requirement.
- Multiple worktrees for one PR and branch suffix matching: existing conventions, unchanged by this diff.

### Assessment

**Ready to merge? With fixes**

The persistent status and activity separation matches the requirements, but the initial comment baseline loses a concrete class of subsequent comments. This was a read-only review; tests were inspected but not executed.
