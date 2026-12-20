# Verify: octonato/pr-issues-workflow vs main

- target: octonato/pr-issues-workflow vs main (2ea74f3..HEAD)
- repo: /Users/renato/Sources/octonato/jam-factory/pr-issues-workflow
- branch: octonato/pr-issues-workflow
- head: dff72f0
- pr: none
- run: factory:octonato/jam-factory/pr-issues-workflow/session-20261220-1317-c40c5b9/round-1/

## Reviewers

- jam:independent-reviewer: 842 changed lines
- jam:requirements-reviewer: 842 changed lines

## Findings

### F1: Open PR comes back after the branch's PR is merged or closed
- severity: **should-fix**
- location: app/core/dashboard/dashboard.html:4138
- source: **jam:independent-reviewer, jam:requirements-reviewer**

`showOpenPr` hides the button only when `worktreePr` finds an open PR for the branch. `worktreePr` reads `api/prs`, which lists open PRs only. Once the branch's PR is merged or closed, a session that holds `pr.md` shows Open PR again. Finalized sessions stay on the bar, so every finished branch whose worktree is kept hits this. README.md:481 documents the same rule.

**Evidence:** The independent reviewer ran a probe test at `dff72f0`. Setup: a build session with `pr.md`, `api/prs` returns `[]`, and `api/worktrees/pr` returns `https://github.com/acme/foo/pull/7`. Result: `worktreePrUrl.url` holds that PR, and the viewer head still holds `data-action="open-pr"`. For a squash-merged branch, GitHub's compare form still shows the branch's diff and offers Create. One click can open a duplicate PR for work that is already merged. No test covers a merged or closed PR.

**Suggested fix:** In `loadPrForm`, also hide the button when `worktreePrUrl` holds a URL for this worktree. The page already fetches the branch's PR in any state into `worktreePrUrl` (dashboard.html:2077). Add a test with a merged PR, and update README.md:481.

### F2: Finalize loses the deferral reasons when the walk stops on `Fix`
- severity: **should-fix**
- location: claude-plugin/skills/finalize-session/SKILL.md:121
- source: **jam:independent-reviewer, jam:requirements-reviewer**

The redraft rule rests on a flag that lives only in the current run (SKILL.md:71). The skill saves the reason for deferring an entry nowhere. `Keep` and `Issue` only add `- reviewed: yes`, and `deferred.md` has no reason field (claude-plugin/skills/take/state.md:200). A walk that ends on a `Fix` stops at SKILL.md:82, before **PR description** runs. The codex, gemini and antigravity copies hold the same text.

**Evidence:**
1. `deferred.md` holds E1 and E2.
2. Run 1 of `/jam:finalize-session`: pick `Walk`, `Keep` E1 with a reason, then `Fix` E2. The skill stops at SKILL.md:82.
3. `/jam:resume` implements the fix. With `lastRound: true`, it reaches take's **Done**, which redrafts `pr.md`. That draft lists the deferred entries but gives no reasons.
4. Run 2: E1 holds `- reviewed: yes`, so the walk has no entry to cover. Step 1 of **PR description** reuses `pr.md`.

The approved PR description never says why E1 was deferred, though the walk covered it. The change exists to add that reason.

**Suggested fix:** Save the reason in `deferred.md`, for example as a `- reason:` line next to `- reviewed: yes`, and make both drafts include it. Or redraft whenever `deferred.md` holds a reviewed entry. Apply it in all four plugin copies.

### F3: take's Done drafts a new PR, and shows its link, on branches that already have a PR
- severity: **should-fix**
- location: claude-plugin/skills/take/SKILL.md:231
- source: **jam:independent-reviewer, jam:requirements-reviewer**

Step 2 of **Done** writes `pr.md`, and step 3 shows a new-PR link, whenever `prEnabled` is not `false`. Neither step checks the session's flow or whether the branch already has an open PR. Three other flows end in this section: `/jam:feedback` (claude-plugin/skills/feedback/SKILL.md:72), `/jam:review --fix` on a done build or vibe session (claude-plugin/skills/review/SKILL.md:77), and a review session's **Fix** (line 189 of the same file). The codex, gemini and antigravity copies have the same step.

**Evidence:**
1. Branch `octonato/x` has open PR #42 and a done build session.
2. Run `/jam:feedback`. It imports feedback from PR #42 and ends in take's **Done**.
3. `repo_config` returns no `prEnabled`, so **Done** overwrites `pr.md` and shows a link to `compare/main...octonato%2Fx`. That is GitHub's new-PR form for a branch that already has PR #42.
4. Run `/jam:review --fix` in a review session instead. Its **Checks** step 3 requires the coworker's PR to be `OPEN`. **Done** still writes `pr.md` into the review session and offers a new PR for the coworker's branch.

Jam Board hides its button in both cases. Only the terminal is wrong.

**Suggested fix:** Skip step 2 for `flow: review`. For build and vibe sessions, drop the PR link, or the whole step, when `gh pr view --json state` reports an `OPEN` PR. Apply it in all four plugin copies.

### F5: Open PR uses the worktree's current branch, not the session's branch
- severity: **nit**
- location: app/core/dashboard/dashboard.html:4154
- source: **jam:requirements-reviewer, jam:independent-reviewer**

`loadPrForm` passes `worktree.branch` to `prDraftUrl`. `loadSessions` replaces the session's full `branch` with the folder key (dashboard.html:1473), and the page matches sessions to worktrees by path. If a linked worktree switches to a new branch, an older session's button opens `{base}...{new branch}` with the old draft.

**Suggested fix:** Hide the button when the last segment of `worktree.branch` differs from the session's `branch`.

### F6: GLOSSARY.md has no Open PR entry
- severity: **nit**
- location: GLOSSARY.md:28
- source: **jam:independent-reviewer**

`AGENTS.md` says a change that adds a Jam Board concept defines it in `GLOSSARY.md`. This change adds the Open PR page action, and README.md:481 names it in bold. Its sibling page action, **Submit** (GLOSSARY.md:72), has an entry. The new **PR draft** entry mentions the page but does not name the button. The message of commit `dff72f0` says the glossary covers the button.

**Suggested fix:** Add an **Open PR** entry next to **Submit**: the Jam Board page action that opens GitHub's new-PR form, filled with the session's PR draft.

## Dropped

- F4: Submit closes the tab when the review was posted but its record failed: fails rule 4: on the 500 reply `Posted {url}, but could not write submitted.md: …`, `submitRound` closes the blank tab (dashboard.html:3798) and shows the reply, URL included. The test "Submit closes the tab when the post fails or names no https URL" (app/core/dashboard/dashboard.test.cjs:1918) asserts this case on purpose. It is a design choice, not a failure. See Q1.

## Open questions

- Q1 (F4): GitHub accepted the post, but `submitted.md` failed to record it. Should Submit point the tab at the posted review instead of closing it?
- Q2 (F5): Should a session's Open PR button follow the worktree's current branch, or only the branch the session ran on?
- Q3 (F1): Should Open PR stay hidden once the branch has a PR in any state? README.md:481 says "until the branch has an open PR".
- Q4 (F2): Should finalize save each deferral reason in `deferred.md`, or redraft whenever `deferred.md` holds a reviewed entry?
- Q5 (F3): On a branch with an open PR, should take's Done still refresh `pr.md` and only drop the link, or skip the draft entirely? Should a review session ever get a `pr.md`?
- Q6: Nothing caps the length of the prefilled URL, in the skills or in `prDraftUrl`. The gh CLI refuses compare URLs of 8192 characters or more. A redraft with many deferral reasons may pass what GitHub accepts. Should the skill or the page warn?
- Q7: The terminal link relies on the agent to percent-encode a multi-paragraph Markdown body by hand. One unencoded `#` or `&` cuts the body short on GitHub. Should a tool build the link, such as an MCP helper or `jq -rn --arg d … '$d|@uri'`?
- Q8: The button shows from the end of `/jam:take`, before the user pushes. It then opens a compare page for a branch GitHub does not have. Should the button stay hidden, or warn, until the branch has an upstream?
- Q9: Submit opens a blank tab before the POST, and the post runs `gh` calls and a watch scan. The user looks at a blank tab that whole time. Is that an acceptable price for getting past popup blockers?
- Q10: Sessions run in the main checkout get no Open PR button, because `findWorktree` looks only at linked worktrees. Is that intended?
- Q11: `/jam:finalize-session` shows a new-PR draft and link even when the branch already has an open PR. The old `.nogit/pr-description.yaml` flow did the same. Should it drop the link then, as F3 asks for take's Done?
- Q12: `/jam:resume`, `/jam:feedback` and `/jam:review` do not pre-allow `Bash(git log *)`. They now reach take's Done, which runs `git log` to draft the PR, so the user gets a permission prompt there. Should their `allowed-tools` add it, as take's now does?
- Q13: The Open PR button can flash on a branch with an open PR until the PR list loads. Is that acceptable?
- Q14: `api/prs` lists at most 100 open PRs (app/core/src/server/prs.rs:505). In a large repo it can miss the branch's PR, and Open PR then shows despite the open PR. Is that acceptable?
