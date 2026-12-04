# Deferred: session-20261204-0958-468a2f3

### E1: The blocked-review test misses the state the skills write
- round: 1 (F1)
- location: app/core/dashboard/dashboard.test.cjs:439
- issue: none

The test blocks a branch session at `verify` with `round: 1`, but a blocked first review stays at `round: 0`. No test covers the `current: -1` path of the new round-0 branch case in `app/core/dashboard/dashboard.html:3896`.

**Suggested fix:** Add a case for `{ flow: 'vibe', origin: 'branch', stage: 'blocked', round: 0, blocked: { stage: 'verify', reason: 'dirty worktree' } }` asserting `request0:done done0:pending`, or the drawing Q1 settles on. Change the reason of the round-1 case to `dirty worktree`.

### E2: Should a branch session at round 0, blocked at verify, draw Review 1?
- round: 1 (Q1)
- location: app/core/dashboard/dashboard.html:3896

Jam Board draws only Request and Done (pending), with no node for the blocked review. A build session draws Review 1 as blocked in the same state. A request vibe session at round 0 has the same gap.

**Suggested fix:** Decide the drawing; if Review 1 should show, route round 0 at `verify` through `roundFlowNodes`.

### E3: Dots mark review, triage and impl as past at round 0, stage done
- round: 1 (Q2)
- location: app/core/dashboard/dashboard.html

A branch session at `round: 0`, `stage: done` ran none of those phases. The state lasts only until `/jam:review` or `/jam:feedback` moves it on.

**Suggested fix:** Decide whether the dots need a special case.

### E4: Branch-started sessions created before this change hold no origin
- round: 1 (Q3)
- location: claude-plugin/skills/take/vibe.md

They keep drawing a done Implement card before their first review. Only local dev sessions are affected.

**Suggested fix:** Add `"origin": "branch"` to their `session.json` by hand, or archive them.
