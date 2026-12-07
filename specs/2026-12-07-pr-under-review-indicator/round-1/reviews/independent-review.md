NEEDS WORK

## Findings

- **should-fix** — `app/core/src/server/watch.rs:718` (`apply_submission`; legacy head resolution at `watch.rs:518`): Recovering an existing submitted review discards a legacy dismissal and brings back already acknowledged commits. A persisted pre-change watch can have `head = ccc`, `dismissed = ccc`, and an older submitted review of `bbb`. On startup, scanning that existing `submitted.md` sets `submitted` and resets `acknowledged_head`; for legacy records without `head`, the next complete comment poll resolves review 7 to `bbb` and sets that as the acknowledgment. Notifications then compare `ccc != bbb`, ignoring the persisted `dismissed = ccc`, and turn red despite no new commit or comment. Preserve the legacy dismissed head when importing a submission that predates the existing acknowledgment.

## Questions

None.

## Verification

Reviewed `d050e76a70ca8a86d5f2f3e4cb33857294bef0d7..49011977cab2bd625db5ff90c932f395177c3d83`, at head `49011977cab2bd625db5ff90c932f395177c3d83`, using its log, diff, and surrounding code.

- `cargo test -p jam-board-core`: passed 335 unit tests, 50 server integration tests, and 12 version-script tests.
- `node --test app/core/dashboard/dashboard.test.cjs`: passed all 508 tests.
- Mutation verification was unavailable: creating the required detached temporary worktree failed because the sandbox denied writes to the main checkout's `.git/worktrees`; the escalation request was interrupted. No mutation ran. The finding uses the concrete legacy migration scenario above.
- No source code or existing Git state was changed.
