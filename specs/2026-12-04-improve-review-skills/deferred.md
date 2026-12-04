# Deferred: session-20261204-1118-fa1c7d9

### E1: The new skill summary promises a review session to a branch with an unfinished session
- round: 1 (F1)
- location: claude-plugin/skills/review/SKILL.md:4

The new description says "Otherwise it reviews the branch's open PR, or the PR you name, as a review session." A branch with a live build or vibe session that is not `done` gets no review session. **Session round** step 3 (SKILL.md:68) stops and tells the user to finish the session with `/jam:resume`. The same sentence is in codex-plugin/skills/review/SKILL.md:3, gemini-plugin/skills/review/SKILL.md:3, antigravity-plugin/skills/review/SKILL.md:4, gemini-plugin/commands/review.toml:1, README.md:664 and README.md:688.

**Suggested fix:** Replace "Otherwise" with "When it has no live session", the condition the old sentence used. Make the same edit in every copy listed above.

### E2: The no-PR message on the base branch suggests two ways forward that both fail
- round: 1 (F2)
- location: claude-plugin/skills/review/SKILL.md:97

On the base branch with no session, `/jam:review` now reaches **Checks** step 2 and says "open a PR, or run `/jam:review --fix`". Neither works there. `--fix` goes to **Start from the branch** step 1 in claude-plugin/skills/take/vibe.md:41, which runs **New vibe session** step 3 (vibe.md:25) and stops with "create a feature branch". Before this change, `/jam:review` on the base branch reached that stop at once. The Codex, Gemini and Antigravity copies hold the same text.

**Suggested fix:** In **Checks** step 2, when the branch has no PR, first run steps 1 to 3 of **New vibe session** in `vibe.md`. The base branch then gets the "create a feature branch" stop. Only a feature branch gets the two ways forward.

### E3: Own branch with unpushed commits blocks in a review session
- round: 1 (Q1)
- location: claude-plugin/skills/review/SKILL.md:142

Take your own branch with an open PR, unpushed local commits and no live session. `/jam:review` now starts a review session, then blocks at **Verify** step 2: HEAD differs from `headRefOid`. The blocked reason tells the user to run `gh pr checkout {pr} --force`, which drops the unpushed commits. The blocked review stays live, so a later `/jam:review --fix` resumes it instead of starting a vibe session.

**Suggested fix:** none given. Decide whether this case is accepted.

### E4: No review-only path on a branch with no session and no PR
- round: 1 (Q2)
- location: claude-plugin/skills/review/SKILL.md:86

Before this change, `/jam:review` on a branch with no session reviewed local HEAD and stopped before triage. Now a branch with no session and no PR, or with unpushed commits, can only be reviewed with `--fix`, which goes on through triage and commits the fixes.

**Suggested fix:** none given. Decide whether this is intended.
