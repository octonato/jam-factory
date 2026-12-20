# Deferred: session-20261220-1317-c40c5b9

### E1: Open PR uses the worktree's current branch, not the session's branch
- round: 1 (F5, Q2)
- location: app/core/dashboard/dashboard.html:4154
- issue: none
- reviewed: yes

`loadPrForm` passes `worktree.branch` to `prDraftUrl`. `loadSessions` replaces the session's full `branch` with the folder key (dashboard.html:1473), and the page matches sessions to worktrees by path. If a linked worktree switches to a new branch, an older session's button opens `{base}...{new branch}` with the old draft.

**Suggested fix:** Hide the button when the last segment of `worktree.branch` differs from the session's `branch`.

### E2: GLOSSARY.md has no Open PR entry
- round: 1 (F6)
- location: GLOSSARY.md:28
- issue: none

`AGENTS.md` says a change that adds a Jam Board concept defines it in `GLOSSARY.md`. This change adds the Open PR page action. Its sibling page action, **Submit** (GLOSSARY.md:72), has an entry.

**Suggested fix:** Add an **Open PR** entry next to **Submit**: the Jam Board page action that opens GitHub's new-PR form, filled with the session's PR draft.

### E3: Submit closes the tab when the post succeeded but its record failed
- round: 1 (Q1)
- location: app/core/dashboard/dashboard.html:3798
- issue: none
- reviewed: yes

GitHub accepted the post, but `submitted.md` failed to record it. Should Submit point the tab at the posted review instead of closing it?

**Suggested fix:** Parse the URL from the `Posted {url}, but …` reply and point the tab at it.

### E4: Nothing caps the length of the prefilled PR URL
- round: 1 (Q6)
- location: app/core/dashboard/dashboard.html (prDraftUrl); claude-plugin/skills/take/SKILL.md (PR draft)
- issue: none
- reviewed: yes

The gh CLI refuses compare URLs of 8192 characters or more. A redraft with many deferral reasons may pass what GitHub accepts.

**Suggested fix:** Warn, or trim the body, when the URL passes about 8000 characters.

### E5: The terminal PR link relies on hand percent-encoding
- round: 1 (Q7)
- location: claude-plugin/skills/take/SKILL.md (PR draft)
- issue: none
- reviewed: yes

The agent percent-encodes a multi-paragraph Markdown body by hand. One unencoded `#` or `&` cuts the body short on GitHub.

**Suggested fix:** Build the link with a tool, such as an MCP helper or `jq -rn --arg d … '$d|@uri'`.

### E7: Submit shows a blank tab during the post
- round: 1 (Q9)
- location: app/core/dashboard/dashboard.html (submitRound)
- issue: none

Submit opens a blank tab before the POST, which runs `gh` calls and a watch scan. The user looks at a blank tab that whole time.

**Suggested fix:** Write a short "Posting…" page into the blank tab.

### E8: No Open PR button for sessions in the main checkout
- round: 1 (Q10)
- location: app/core/dashboard/dashboard.html (loadPrForm)
- issue: none

`findWorktree` looks only at linked worktrees, so sessions run in the main checkout get no Open PR button.

**Suggested fix:** Look the session's worktree up among the main checkouts too.

### E9: Finalize shows a new-PR link when the branch already has a PR
- round: 1 (Q11)
- location: claude-plugin/skills/finalize-session/SKILL.md (PR description)
- issue: none

`/jam:finalize-session` shows a new-PR draft and link even when the branch already has an open PR. The old `.nogit/pr-description.yaml` flow did the same.

**Suggested fix:** Check with `gh pr view` as take's Done does after T8, and drop the link when the branch has a PR.

### E10: resume, feedback and review prompt for git log at Done
- round: 1 (Q12)
- location: claude-plugin/skills/resume/SKILL.md, feedback/SKILL.md, review/SKILL.md (allowed-tools)
- issue: none

These skills reach take's Done, which runs `git log` to draft the PR, but their `allowed-tools` don't pre-allow `Bash(git log *)`.

**Suggested fix:** Add `Bash(git log *)` and `Bash(gh pr view *)` to their `allowed-tools`.

### E11: Open PR flashes until the PR list loads
- round: 1 (Q13)
- location: app/core/dashboard/dashboard.html (showOpenPr)
- issue: none

On a branch with an open PR, the button can show for one render pass until the PR list loads.

**Suggested fix:** Hide the button until the PR list for the repo has loaded once.

### E12: api/prs lists at most 100 open PRs
- round: 1 (Q14)
- location: app/core/src/server/prs.rs:505
- issue: none

In a large repo the list can miss the branch's PR, and Open PR then shows despite the open PR.

**Suggested fix:** None needed once T6 hides the button on `worktreePrUrl`, which looks up the branch's own PR.
