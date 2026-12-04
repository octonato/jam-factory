# Branch-started vibe session drawing Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Jam Board draws a vibe session started from the branch as a review loop, with no round-1 Implement card.

**Architecture:** `vibe.md` **Start from the branch** writes `origin: "branch"` into `session.json`. The dashboard reads that field to pick the phase list of the status dots, to skip round 1's Implement node and to pick the default file before the first round.

**Tech Stack:** Plain JavaScript in `app/core/dashboard/dashboard.html`, tested with `node --test app/core/dashboard/dashboard.test.cjs`. Markdown skills in four plugin folders.

**Spec:** `spec.md` in this session.

## Global Constraints

- The field is `origin`, with the single value `branch`. A missing field means the session started from a request.
- A vibe session without `origin` keeps its current drawing. All existing dashboard tests stay green unchanged.
- The four plugins' `take/vibe.md` and `take/state.md` get the identical text change.
- Code comments follow the comment rules in `~/.claude/CLAUDE.md`: one sentence stating what the thing is or does.

## Review Focus

- A branch-started session blocked at `verify` in round 1: the Review 1 card is the blocked one, and no Implement 1 card appears.
- A branch-started session at `implement` after a `last round` triage of round 1: the final Implement card (round 0) is current, and no Implement 1 card appears.
- A branch-started session at `verify` in round 2: Implement 2 shows as done, Review 2 is current.
- `origin` set on a build session: ignored, the build drawing is unchanged.
- An unknown `origin` value on a vibe session, such as `"other"`: drawn as a plain vibe session.

---

### Task 1: Draw a branch-started vibe session on Jam Board

**Files:**
- Modify: `app/core/dashboard/dashboard.html` (`FLOWS` near line 1210, `flowOf` near line 2074, `defaultFile` near line 3633, `vibeDefaultFile` near line 3661, `roundFlowNodes` near line 3815, `vibeFlowNodes` near line 3878)
- Test: `app/core/dashboard/dashboard.test.cjs` (next to the vibe tests near line 394)

**Interfaces:**
- Produces: `startedFromBranch(session) -> boolean`: true when `session.flow === 'vibe'` and `session.origin === 'branch'`.
- Produces: a flow entry for the branch-started vibe session with `phases: ['review', 'triage', 'impl', 'done']` and the same `stagePhase` as `FLOWS.vibe`. `flowOf(session)` returns it when `startedFromBranch(session)`.

- [ ] **Step 1: Write the failing tests**

Use the `dashboard()` and `nodeLine(app, expression)` helpers of the vibe tests.

```js
test('a vibe session started from the branch starts its first round at Review', () => {
  const app = dashboard()
  app.context.session = { flow: 'vibe', origin: 'branch', stage: 'verify', round: 1 }
  assert.equal(nodeLine(app, 'buildNodes(session, ["tasks.md"], [])'), 'request0:done review1:current triage1:pending done0:pending')
  assert.equal(app.run('sessionProblem(session)'), null)

  app.context.session = { flow: 'vibe', origin: 'branch', stage: 'triage', round: 1 }
  assert.equal(app.run('sessionProblem(session)'), null)

  app.context.session = { flow: 'vibe', origin: 'branch', stage: 'implement', round: 1 }
  assert.equal(
    nodeLine(app, 'buildNodes(session, ["tasks.md", "round-1/report.md", "round-1/triage.md"], [], { 1: "next round" })'),
    'request0:done review1:done triage1:done implement2:current review2:pending triage2:pending done0:pending',
  )

  app.context.session = { flow: 'vibe', origin: 'branch', stage: 'verify', round: 2 }
  assert.equal(
    nodeLine(app, 'buildNodes(session, ["tasks.md", "round-1/report.md", "round-1/triage.md"], [], { 1: "next round" })'),
    'request0:done review1:done triage1:done implement2:done review2:current triage2:pending done0:pending',
  )
})

test('a vibe session started from the branch keeps no Implement 1 when blocked or on its last round', () => {
  const app = dashboard()
  app.context.session = { flow: 'vibe', origin: 'branch', stage: 'blocked', round: 1, blocked: { stage: 'verify', reason: 'no report' } }
  assert.equal(nodeLine(app, 'buildNodes(session, ["tasks.md"], [])'), 'request0:done review1:blocked triage1:pending done0:pending')

  app.context.session = { flow: 'vibe', origin: 'branch', stage: 'implement', round: 1, lastRound: true }
  assert.equal(
    nodeLine(app, 'buildNodes(session, ["tasks.md", "round-1/report.md", "round-1/triage.md"], [], { 1: "last round" })'),
    'request0:done review1:done triage1:done implement0:current done0:pending',
  )
})

test('a vibe session started from the branch shows its request before its first round', () => {
  const app = dashboard()
  app.context.session = { flow: 'vibe', origin: 'branch', stage: 'done', round: 0 }
  assert.equal(nodeLine(app, 'buildNodes(session, ["tasks.md"], [])'), 'request0:done done0:done')
  assert.equal(app.run('defaultFile(session, ["request.md", "tasks.md"], 0)'), 'request.md')
})

test('the dots of a vibe session started from the branch run review, triage, impl, done', () => {
  const app = dashboard()
  app.context.session = { flow: 'vibe', origin: 'branch', stage: 'verify', round: 1 }
  const dots = [...app.run('indicator(session)').matchAll(/class="dot (\w+)[^"]*" title="(\w+)"/g)].map((m) => `${m[2]}:${m[1]}`)
  assert.deepEqual(dots, ['review:current', 'triage:future', 'impl:future', 'done:future'])
})

test('origin changes only a vibe session', () => {
  const app = dashboard()
  app.context.session = { flow: 'build', origin: 'branch', stage: 'verify', round: 1 }
  const build = nodeLine(app, 'buildNodes(session, ["tasks.md"], [])')
  app.context.session = { flow: 'build', stage: 'verify', round: 1 }
  assert.equal(build, nodeLine(app, 'buildNodes(session, ["tasks.md"], [])'))

  app.context.session = { flow: 'vibe', origin: 'other', stage: 'verify', round: 1 }
  assert.equal(nodeLine(app, 'buildNodes(session, ["tasks.md"], [])'), 'request0:done implement1:done review1:current triage1:pending done0:pending')
})
```

If an expected line differs from what the existing round logic produces for an unrelated reason (for example the pending `triage` node of the open round), check it against the build-session tests and fix the expectation, not the round logic. The required properties are: no `implement1` node for a branch-started session, and the current node as listed.

- [ ] **Step 2: Run the tests to verify they fail**

Run: `node --test app/core/dashboard/dashboard.test.cjs`
Expected: the five new tests FAIL; the others pass.

- [ ] **Step 3: Implement**

- Add `startedFromBranch(session)` next to `sessionFlow`.
- Add the branch-started flow entry next to `FLOWS.vibe` and return it from `flowOf` when `startedFromBranch(session)`.
- In `roundFlowNodes`, skip the Implement node of round 1 when `startedFromBranch(session)`, next to the existing `finalize` check.
- In `vibeFlowNodes`, before the first round, a branch-started session gets only the Request and Done nodes, with Done current at `stage: done`.
- In `vibeDefaultFile`, return `request.md` at `stage: done` for a branch-started session.

- [ ] **Step 4: Run the tests to verify they pass**

Run: `node --test app/core/dashboard/dashboard.test.cjs`
Expected: all tests PASS.

- [ ] **Step 5: Commit**

### Task 2: Mark a vibe session started from the branch

**Files:**
- Modify: `claude-plugin/skills/take/vibe.md:47`, `antigravity-plugin/skills/take/vibe.md:47`, `codex-plugin/skills/take/vibe.md:47`, `gemini-plugin/skills/take/vibe.md:47`
- Modify: `claude-plugin/skills/take/state.md:130`, `antigravity-plugin/skills/take/state.md:130`, `codex-plugin/skills/take/state.md:130`, `gemini-plugin/skills/take/state.md:130`

- [ ] **Step 1: Set the field in Start from the branch**

In each `vibe.md`, step 5 of **Start from the branch**, change `Set \`flow: vibe\`, \`stage: done\`,` to `Set \`flow: vibe\`, \`origin: branch\`, \`stage: done\`,`.

- [ ] **Step 2: Document the field**

In each `state.md`, add this bullet right after the `flow` bullet of the `session.json` field list:

```markdown
- `origin`: `branch` when **Start from the branch** in `vibe.md` started the vibe session. Jam Board then draws its first round from Review. Only vibe sessions set it. A missing field means the session started from a request.
```

- [ ] **Step 3: Check the four plugins agree**

Run: `grep -rn "origin" claude-plugin/skills/take antigravity-plugin/skills/take codex-plugin/skills/take gemini-plugin/skills/take`
Expected: one `origin: branch` line in each `vibe.md` and one `origin` bullet in each `state.md`, with identical text.

- [ ] **Step 4: Commit**
