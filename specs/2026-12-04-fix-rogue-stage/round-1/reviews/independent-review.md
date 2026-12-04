READY TO PUSH

The change does what was asked. A vibe session with `origin: branch` draws round 1 from Review. Later rounds keep their Implement card. The dots run review, triage, impl, done. Before round 1, at stage `done`, the timeline holds only Request and Done, and the pane opens `request.md`. Other sessions keep their drawing. All four plugins get the same skill text. Every changed file belongs to the task.

## Findings

1. **nit**: `app/core/dashboard/dashboard.test.cjs:439` and `app/core/dashboard/dashboard.html:3896`. The blocked test uses a state the skills never produce, and the real state has no test.
   - The test blocks at `verify` with `round: 1` and no `round-1/` files. The first review blocks at `round: 0`. In `claude-plugin/skills/take/SKILL.md` **Verify**, step 1 blocks a dirty worktree before step 2 adds one to `round`. Step 6 lowers `round` back to 0 on "no report".
   - At `round: 0`, `vibeFlowNodes` takes the new branch case. No test covers its non-done branch (`current: -1`). I changed `current: phaseStage(session) === 'done' ? 1 : -1` to `current: 1`, and all 457 tests still passed. With that change, the board draws Done as `blocked`, with the reason, before any round.

## Questions

1. **Should a branch session at `round: 0` and stage `verify` draw Review 1, including when it is blocked there?**
   - Scenario: run `/jam:review` on a branch with no session and an uncommitted file. The session blocks with `dirty worktree` at `round: 0`. Jam Board draws Request, then Done (pending). It draws no Review node and no blocked node.
   - The dots still show review as blocked. The step label says "blocked at review", and the pane opens `session.json`.
   - The build flow draws Review 1 as blocked in the same state, because `shownRounds` adds the open round. A request vibe session at round 0 has the same gap as the branch session, so the gap predates this change.
   - Option (a), keep it: this matches the spec's "before its first round it shows only Request and Done". The cost: a blocked first review has no node on the timeline.
   - Option (b), draw round 0 at `verify` through `roundFlowNodes`: the first review gets its node and its reason. The cost: branch and request vibe sessions then differ at round 0.
2. **Is it fine that the dots mark review, triage and impl as past at `round: 0`, stage `done`?** The session ran none of them. Every flow marks all phases past at `done`; a request vibe session at round 0 also shows review and triage as past. The state lasts only a moment: `/jam:review` sets `verify` next, and `/jam:feedback` sets `triage` after it saves the feedback.
3. **Do sessions that Start from the branch created before this change need a fix-up?** They hold no `origin`. They keep the old drawing, and `state.md` reads them as started from a request. No release tag contains de5614e, so only local dev sessions are affected.

## Verification

- Target: `468a2f3..e59a660` on `octonato/fix-rogue-stage` (commits 356b4ee and e59a660). Reviewed at e59a660.
- I ran `node --test app/core/dashboard/dashboard.test.cjs` at HEAD: 457 pass, 0 fail.
- I ran the HEAD tests against the base `dashboard.html` (468a2f3). 4 of the 5 new tests fail there. "origin changes only a vibe session" passes on the base, as expected: it checks behaviour that does not change.
- I probed scenarios on HEAD with a scratch copy of the test harness:
  - round 1 triage after `/jam:feedback`: `request0 review1 triage1:current done0`, with no Implement 1.
  - round 1 `finalize`: no Implement node.
  - round 3 after a round 2 `finalize`: `implement2` kept, then `review3:current`.
  - fix implement blocked after round 1: `implement2:blocked`.
  - In each one, the dots, the step label and the default file matched the timeline.
- Mutations ran in a throwaway worktree at e59a660, made with `git worktree add --detach` and then removed:
  - Drop the `vibe` check from `startedFromBranch`: caught by "origin changes only a vibe session".
  - Make `vibeDefaultFile` always return `tasks.md` at `done`: caught.
  - Force the round-0 `current` to 1: not caught (finding 1).
- Data path: `/api/sessions` passes `session.json` through whole (`app/core/src/server/api.rs:111`, `dashboard.html:1852`). `start_session` keeps unknown fields. So `origin` reaches the board.
- The added `origin` lines in `vibe.md` and `state.md` are byte-identical in all four plugins. `grep -F -c` returns 1 for each file.
- `AGENTS.md`: the change adds no new Jam Board term. `GLOSSARY.md` already describes the vibe session that `/jam:review` and `/jam:feedback` start.
- I did not run `cargo test`, because the change touches no Rust code.
