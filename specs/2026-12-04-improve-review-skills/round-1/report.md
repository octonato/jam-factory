# Verify: fa1c7d9..HEAD

- target: fa1c7d9..HEAD
- repo: /Users/renato/Sources/octonato/jam-factory/improve-review-skills
- branch: octonato/improve-review-skills
- head: c825895
- pr: none
- run: factory:octonato/jam-factory/improve-review-skills/session-20261204-1118-fa1c7d9/round-1/

## Reviewers

- jam:independent-reviewer: random pick, 58 changed lines

## Findings

### F1: The new skill summary promises a review session to a branch with an unfinished session
- severity: **nit**
- location: claude-plugin/skills/review/SKILL.md:4
- source: **jam:independent-reviewer**

The new description says "Otherwise it reviews the branch's open PR, or the PR you name, as a review session." A branch with a live build or vibe session that is not `done` gets no review session. **Session round** step 3 (SKILL.md:68) stops and tells the user to finish the session with `/jam:resume`. The same sentence is in codex-plugin/skills/review/SKILL.md:3, gemini-plugin/skills/review/SKILL.md:3, antigravity-plugin/skills/review/SKILL.md:4, gemini-plugin/commands/review.toml:1, README.md:664 and README.md:688.

The reviewer also named two other gaps: a done session with a PR argument (SKILL.md:66), and `--fix` with a PR argument in GLOSSARY.md:16. The old text had both gaps, so they fail rule 1 and are not part of this finding.

**Suggested fix:** Replace "Otherwise" with "When it has no live session", the condition the old sentence used. Make the same edit in every copy listed above.

### F2: The no-PR message on the base branch suggests two ways forward that both fail
- severity: **nit**
- location: claude-plugin/skills/review/SKILL.md:97
- source: **jam:independent-reviewer**

On the base branch with no session, `/jam:review` now reaches **Checks** step 2 and says "open a PR, or run `/jam:review --fix`". Neither works there. A PR from the base branch into itself is not possible. `--fix` goes to **Start from the branch** step 1 in claude-plugin/skills/take/vibe.md:41, which runs **New vibe session** step 3 (vibe.md:25) and stops with "create a feature branch". Before this change, `/jam:review` on the base branch reached that stop at once. The Codex, Gemini and Antigravity copies hold the same text, at lines 94, 93 and 94 of their review `SKILL.md`.

**Suggested fix:** In **Checks** step 2, when the branch has no PR, first run steps 1 to 3 of **New vibe session** in `vibe.md`. The base branch then gets the "create a feature branch" stop. Only a feature branch gets the two ways forward.

## Dropped

## Open questions

- Q1: Take your own branch with an open PR, unpushed local commits and no live session. `/jam:review` now calls `start_session` in **New session** (SKILL.md:130), then blocks at **Verify** step 2 (SKILL.md:142 (142-143)). `git pull --ff-only` succeeds and changes nothing, so HEAD still differs from `headRefOid`. The blocked reason tells the user to run `gh pr checkout {pr} --force`, which resets the local branch and drops the unpushed commits. The blocked review stays live, so a later `/jam:review --fix` resumes it (SKILL.md:87) instead of starting a vibe session. The user must archive it on Jam Board first. The blocked text is older than this change, but the change makes this the default path for that branch. Is that accepted as part of "almost always a coworker's PR"?
- Q2: Before this change, `/jam:review` on a branch with no session reviewed local HEAD and stopped before triage. The user could fix later with `--fix`. Now a branch with no session and no PR, or with unpushed commits, can only be reviewed with `--fix`, which goes on through triage and commits the fixes. Is losing the review-only step on such a branch intended?
