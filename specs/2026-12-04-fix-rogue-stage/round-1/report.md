# Verify: 468a2f3..HEAD

- target: 468a2f3..HEAD
- repo: /Users/renato/Sources/octonato/jam-factory/fix-rogue-stage
- branch: octonato/fix-rogue-stage
- head: e59a660
- pr: none
- run: factory:octonato/jam-factory/fix-rogue-stage/session-20261204-0958-468a2f3/round-1/

## Reviewers

- jam:independent-reviewer: random pick, 95 changed lines

## Findings

### F1: The blocked-review test misses the state the skills write
- severity: **nit**
- location: app/core/dashboard/dashboard.test.cjs:439
- source: **jam:independent-reviewer**

The test blocks a branch session at `verify` with `round: 1` and reason `no report`, but the skills never write that state. A blocked first review stays at `round: 0`: **Verify** step 1 in `claude-plugin/skills/take/SKILL.md:182` blocks before step 2 adds one to `round`, and step 6 lowers `round` again on `no report`. At `round: 0`, `vibeFlowNodes` takes the new branch case in `app/core/dashboard/dashboard.html:3896`, and no test covers its `current: -1` path: forcing it to `current: 1` keeps all 457 tests green and draws Done as `blocked`, with the reason, before any round.

**Suggested fix:** Add a case for `{ flow: 'vibe', origin: 'branch', stage: 'blocked', round: 0, blocked: { stage: 'verify', reason: 'dirty worktree' } }`. Assert `request0:done done0:pending`, or the drawing that Q1 settles on. Change the reason of the round-1 case at dashboard.test.cjs:441 to `dirty worktree`, which a resumed round 1 can reach.

## Dropped

## Open questions

- Q1 (F1): Should a branch session at `round: 0` and stage `verify`, or blocked at `verify`, draw Review 1? Today Jam Board draws only Request and Done (pending), with no node for the blocked review. The dots, the step label ("blocked at review") and the pane (`session.json`) still show the block. A build session draws Review 1 as blocked in the same state. A request vibe session at round 0 has the same gap, so the gap predates this change.
- Q2: Is it fine that the dots mark review, triage and impl as past at `round: 0`, stage `done`? The session ran none of them. Every flow marks all phases past at `done`. The state lasts only until `/jam:review` sets `verify` or `/jam:feedback` sets `triage`.
- Q3: Do vibe sessions that **Start from the branch** created before this change need a fix-up? They hold no `origin`, so Jam Board keeps drawing a done Implement card before their first review. `state.md` reads them as started from a request. No tag contains de5614e, so only local dev sessions are affected.
