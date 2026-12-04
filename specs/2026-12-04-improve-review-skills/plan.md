# `/jam:review` defaults to a review session — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** On a branch with no live session, `/jam:review` reviews the branch's open PR as a review session that ends at Submit; only `/jam:review --fix` starts a vibe session there.

**Architecture:** The change is prose in the skill files of four plugins. **No session** in `skills/review/SKILL.md` sends every run without `--fix` to **Checks**, which already starts or resumes a review session for the branch's PR. The descriptions, `vibe.md`, `README.md` and `GLOSSARY.md` follow.

**Tech Stack:** Markdown skill files, one TOML command file. No code, no build.

**Spec:** `spec.md` in this session.

## Global Constraints

- Apply each skill change to all four plugins: `claude-plugin`, `codex-plugin`, `gemini-plugin`, `antigravity-plugin`.
- Keep each plugin's own syntax. Codex writes `$jam:review`, `$jam:feedback`, `$jam:take`, `$jam:just-vibe` and "the plugin root's `skills/...`". Claude, Gemini and Antigravity write `/jam:review` and keep their own path form.
- Follow the "How to write" rules in `~/.claude/CLAUDE.md`: short sentences, plain words, active voice, one term per concept.
- Change nothing under `app/`.

## Review Focus

- `/jam:review <commit hash>` on a branch with no live session and no `--fix`: it goes to **Checks**, which checks the hash is a commit of the PR, then starts a review session over `{hash}^..HEAD`.
- `/jam:review --fix` on a branch with a live review and no build or vibe session: it resumes the review and goes to **Fix**. It starts no vibe session.
- `/jam:review` on a branch with no live session and no PR: it stops and names both ways forward, opening a PR or `/jam:review --fix`.
- `/jam:review <pr>` on a branch with a live build or vibe session: it still stops in **Session round** step 1.
- `/jam:review` on a detached HEAD: **Session round** still sends it to **Checks** step 1, which stops.

---

### Task 1: Route `/jam:review` without `--fix` to a review session

**Files:**
- Modify: `{claude,codex,gemini,antigravity}-plugin/skills/review/SKILL.md`: frontmatter `description`, **No session** step 1, **Checks** step 2
- Modify: `{claude,codex,gemini,antigravity}-plugin/skills/take/vibe.md:39`
- Modify: `gemini-plugin/commands/review.toml:1`
- Modify: `README.md`: lines 445, 447, 455, 477-482, 517, 664, 688-689
- Modify: `GLOSSARY.md:16-17`

**Interfaces:**
- Consumes: nothing.
- Produces: nothing other tasks use.

- [ ] **Step 1: Rewrite the `description` of each plugin's `skills/review/SKILL.md` and of `gemini-plugin/commands/review.toml`**

Replace these two sentences:

> When it has no live session, it starts a vibe session for the round. With a PR number or URL, it reviews that PR as a review session.

with:

> Otherwise it reviews the branch's open PR, or the PR you name, as a review session.

Replace:

> Add --fix to triage the findings and commit their fixes, on any branch.

with:

> Add --fix to triage the findings and commit their fixes, on any branch. With --fix and no PR argument, a branch with no live session gets a vibe session for the round instead.

Keep every other sentence of the description as it is.

- [ ] **Step 2: Change **No session** step 1 in each plugin's `skills/review/SKILL.md`**

Replace:

> 1. If I passed a PR number or URL, go to **Checks**.

with:

> 1. If I passed a PR number or URL, or did not pass `--fix`, go to **Checks**. It reviews the PR as a review session.

Steps 2 to 5 stay as they are.

- [ ] **Step 3: Change **Checks** step 2 in each plugin's `skills/review/SKILL.md`**

Replace:

> If the branch has no PR, tell me it has neither a done session nor a PR. Tell me to open a PR, or to start a session with `/jam:take` or `/jam:just-vibe`. Stop.

with:

> If the branch has no PR, tell me it has no live session and no PR. Tell me to open a PR, or to run `/jam:review --fix` to review and fix the branch in a vibe session. Stop.

Codex writes `$jam:review --fix`.

- [ ] **Step 4: Change the first sentence of **Start from the branch** in each plugin's `skills/take/vibe.md`**

Replace `` `/jam:feedback` and `/jam:review` route here `` with `` `/jam:feedback` and `/jam:review --fix` route here ``. Codex writes `` `$jam:feedback` and `$jam:review --fix` ``.

- [ ] **Step 5: Update `README.md`**

In **Review sessions**:

- Line 445 becomes: "When the branch has no live session, `/jam:review` reviews its open PR as a review session. `/jam:review --fix` starts a vibe session instead and adds the round to it. Its request is the title and body of the branch's open PR, or the branch's commit messages when it has no PR. It refuses to run on the base branch. When the branch has a live review session, `/jam:review` resumes it, with or without `--fix`."
- Line 447 begins: "A review session reviews a coworker's PR. Each run is a round: …". Keep the rest of the paragraph.
- Line 455 begins: "Then run `/jam:review`, or `/jam:review <pr>`. The factory stops when the branch has no PR, when the PR is not open, or when the current branch does not hold the PR you named." Keep the rest of the paragraph.
- In the table at lines 477-483, put `/jam:review` first: "Starts a review session for the current branch's PR, or runs its next round." Then `/jam:review <PR number or URL>`: "Same, after it checks that the current branch holds that PR." Append to the `/jam:review --fix` row: "On a branch with no live session and no PR argument, it starts a vibe session instead."

In **Vibe sessions**, line 517: replace "`/jam:review` and `/jam:feedback` start a done vibe session" with "`/jam:review --fix` and `/jam:feedback` start a done vibe session".

In the skills table, line 664: use the same two sentence changes as Step 1, with the README's backtick style (`` `--fix` ``). Keep ", and writes the PR comment to round-N/submit.md without the findings already on the PR" after "as a review session".

In the review table, lines 688-689:

- `/jam:review [PR number, URL or commit hash]`: "Adds a round to the branch's done build or vibe session. Otherwise it reviews the branch's open PR, or the PR you name, as a review session. See [Review sessions](#review-sessions)."
- `/jam:review --fix [PR number, URL or commit hash]`: "Same, then triages the findings and commits their fixes. With no PR argument, a branch with no live session gets a vibe session for the round."

- [ ] **Step 6: Update `GLOSSARY.md`**

- **Vibe**: replace "`/jam:review` and `/jam:feedback` also start one" with "`/jam:review --fix` and `/jam:feedback` also start one".
- **Review**: "`/jam:review` reviews a coworker's PR and writes a PR comment. It starts a review session on a branch with no live session, or for the PR you name."

- [ ] **Step 7: Check that no old routing text is left**

Run: `grep -rn -e "starts a vibe session for the round" -e "neither a done session" -e "and \`/jam:review\` route here" -e "and \`\$jam:review\` route here" -e "and \`/jam:feedback\` start a done" -e "and \`/jam:feedback\` also start" claude-plugin codex-plugin gemini-plugin antigravity-plugin README.md GLOSSARY.md`

Expected: only lines that read "With --fix and no PR argument, … gets a vibe session for the round" or name `/jam:review --fix`. No line says `/jam:review` alone starts a vibe session.

- [ ] **Step 8: Check the plugin copies stay in step**

Run, for each of `codex`, `gemini` and `antigravity`: `git diff --no-index claude-plugin/skills/review/SKILL.md {plugin}-plugin/skills/review/SKILL.md` and the same for `skills/take/vibe.md`.

Expected: the same hunks as before this task. They hold only the plugin syntax listed in Global Constraints.

- [ ] **Step 9: Walk the routing**

Read **Session round**, **No session**, **Checks** and **Routing** of `claude-plugin/skills/review/SKILL.md`. Walk each case:

| Branch state | Call | Expected end |
|---|---|---|
| live build or vibe session at `done` | `/jam:review` | **Session round** step 8 |
| no live session, no live review, open PR | `/jam:review` | **Routing** → **New session** → **Submit** |
| no live session, no live review, open PR | `/jam:review <hash>` | **Checks** step 5, then a review session over `{hash}^..HEAD` |
| no live session, no live review | `/jam:review --fix` | **Start from the branch**, then **Session round** step 5 to step 7 |
| no live session, live review | `/jam:review --fix` | **Routing** resumes the review, then **Fix** |
| no live session, no PR | `/jam:review` | **Checks** step 2 stops and names `/jam:review --fix` |
| live build or vibe session | `/jam:review <pr>` | **Session round** step 1 stops |

Expected: each case lands where the table says.
