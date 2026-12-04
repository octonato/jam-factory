# Spec: show a vibe session started from the branch as a review loop

## Problem

`/jam:review` and `/jam:feedback` start a vibe session for the work already on a branch, as **Start from the branch** in `take/vibe.md` says. That session never runs an Implement step of its own. Its first step is the review or the feedback round.

Jam Board draws it like any vibe session with rounds: Request → Implement 1 → Review 1 → Triage 1 → Done. The Implement 1 card shows as done, with no task behind it. The status dots (impl, review, triage, done) also mark impl as past. Both claim the factory implemented the branch. It did not.

The report also showed `unknown stage "verify"`. That error comes from a Jam Board older than 53f4b05, which added `verify` and `triage` to the vibe flow. Reinstalling the board fixes it. This spec does not change it.

## Change

### Mark the session

- **Start from the branch** in `take/vibe.md`, step 5, adds `origin: "branch"` to the `fields` of `start_session`.
- `take/state.md` documents `origin` under `session.json`: `branch` when **Start from the branch** started the vibe session. A missing field means the session started from a request. Only vibe sessions set it.
- Apply both changes to all four plugins: `claude-plugin`, `antigravity-plugin`, `codex-plugin` and `gemini-plugin`.

### Draw it on Jam Board

In `app/core/dashboard/dashboard.html`, for a vibe session with `origin: "branch"`:

- **Timeline**: round 1 starts at its Review, as a round after a `finalize` triage does. A later round keeps its Implement card, which holds the fixes of the previous triage. With rounds, the timeline reads Request → Review 1 → Triage 1 → Implement 2 → Review 2 → … → Done. Before its first round, it reads Request → Done.
- **Status dots**: the phases are review, triage, impl, done, in that order. The stage map stays the vibe one.
- **Default file**: before its first round, the pane shows `request.md`, since `tasks.md` holds only its heading.

A vibe session without `origin` keeps its current drawing.

### Tests

Add tests in `app/core/dashboard/dashboard.test.cjs`:

- A branch-started vibe session at `verify`, round 1: `request0:done review1:current triage1:pending done0:pending`.
- A branch-started vibe session at `implement`, round 1, after a `next round` triage: the line holds `implement2:current` and no `implement1`.
- A branch-started vibe session at `done`, round 0: `request0:done done0:done`, and `defaultFile` returns `request.md`.
- The indicator of a branch-started vibe session at `verify` marks review as current and impl as future.
- `sessionProblem` returns null for a branch-started vibe session at `verify` and at `triage`.

## How to check

- `just test` in `app/` passes.
- The four plugins' `vibe.md` and `state.md` stay identical to each other, apart from the plugin-specific paths they already differ by.

## Assumptions

- The field is `origin`, with the single value `branch`. A later start path can add another value.
- Sessions started before this change, such as `akka/runtime/wip-kv-internal-rows-patriknw/session-20261204-0953-472144bad`, keep the old drawing until someone adds `"origin": "branch"` to their `session.json` by hand.
- The step label (`default · vibe · review · round 1`) and the `session` pill stay as they are.
- `GLOSSARY.md` needs no new term. `origin` is a `session.json` field, not domain language.
