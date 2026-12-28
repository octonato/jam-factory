# Verify: 4062468..HEAD on octonato/pr-issues-reviews

- target: 40624684d100fd394608a17977dd1d2f75bef6ba..HEAD
- repo: /Users/renato/Sources/octonato/jam-factory/pr-issues-reviews
- branch: octonato/pr-issues-reviews
- head: 3b1f610
- pr: none
- run: factory:octonato/jam-factory/pr-issues-reviews/session-20261224-1806-c76cb01/round-1/

## Reviewers

- independent-reviewer: 1479 changed lines
- requirements-reviewer: 1479 changed lines

## Findings

### F3: `/jam:finalize-session` can use another branch's draft, or an older one, for this PR
- severity: **should-fix**
- location: claude-plugin/skills/finalize-session/SKILL.md:126
- source: **independent-reviewer, requirements-reviewer**

When the draft file differs from the session's `pr.md`, the skill says "I edited it by hand. Use the file's version". A difference does not prove a hand edit. The session's `pr.md` belongs to one branch, but the draft file is one fixed path per worktree and names no branch. The same rule is in `codex-plugin/skills/finalize-session/SKILL.md:122`, `gemini-plugin/skills/finalize-session/SKILL.md:121` and `antigravity-plugin/skills/finalize-session/SKILL.md:122`.

**Evidence:** `claude-plugin/scripts/draft.sh:50` builds the path from the worktree root only. `README.md:484` supports sessions in the main checkout, where the user switches branches.

Scenario A, another branch's draft:

1. `/jam:take` finishes on `me/a`. The session's `pr.md` and the draft file hold draft A.
2. The user switches to `me/b` in the same checkout. `/jam:take` or `/jam:gh-pr-create` replaces the draft file with draft B.
3. The user switches back to `me/a` and runs `/jam:finalize-session`, with no deferred entry to walk.
4. The skill finds a difference, says the user edited the file, and picks draft B for A's PR. On approval, step 6 writes draft B over A's `pr.md`. The Open PR button then shows it too.

I ran the script part in a scratch repo. `draft.sh dir` printed the same folder on both branches. On `me/a`, the link was `https://github.com/o/r/compare/main...me%2Fa?expand=1&title=feat%3A%20B&body=B%20body`.

Scenario B, a regression: the session's `pr.md` changes after `/jam:take`, and the draft file does not. The older draft file wins. Before this change, the skill reused the session's `pr.md`.

The approval step shows the draft, so the user can catch both cases. The one-line message gives the wrong reason.

**Suggested fix:** When the two drafts differ, show both and ask which one to use. Or record the branch with the draft, and ignore the draft of another branch. The second option alone does not fix scenario B. Apply the fix to all four plugins.

### F4: `/jam:finalize-session` overwrites hand edits without a word when it redrafts
- severity: **should-fix**
- location: claude-plugin/skills/finalize-session/SKILL.md:132
- source: **requirements-reviewer, independent-reviewer (as a question)**

The skill keeps hand edits only when it reuses the session's `pr.md`. When it redrafts, it drafts from the session files and never mentions the edits. Step 3 replaces the draft file before the user approves anything in step 5. The same step is in `codex-plugin/skills/finalize-session/SKILL.md:128`, `gemini-plugin/skills/finalize-session/SKILL.md:127` and `antigravity-plugin/skills/finalize-session/SKILL.md:128`.

**Evidence:** The failing scenario follows from lines 125, 131, 132 and 147 of the skill:

1. `/jam:take` writes `.jam-factory/drafts/pr.md`.
2. The user rewrites the description in that file.
3. The user runs `/jam:finalize-session`, picks `Walk` and keeps one deferred entry.
4. The first bullet of step 1 applies, so the skill redrafts from the session files.
5. Step 3 replaces the file. The user's text is gone. Git ignores the file, so git cannot restore it.

Before this change, the redraft was saved only after approval.

**Suggested fix:** Before a redraft, compare the draft file with the session's `pr.md`. When they differ, start the redraft from the file's text, or ask first. Solve it together with F3, because both need to know where the file's text comes from.

### F5: A script failure in the deferred walk says "stop"
- severity: **nit**
- location: claude-plugin/skills/finalize-session/SKILL.md:93
- source: **independent-reviewer**

The `Issue` choice now follows `claude-plugin/commands/gh-issue-create.md` as a whole. Lines 42 and 54 of that file say to show the message and stop when `draft.sh` fails. Read literally, this ends the walk before the skill marks the entry and finalizes the session. The **PR description** section handles the same failure with "tell me its message in one line and go on" (line 146). The other three plugins have the same text.

**Suggested fix:** In the `Issue` choice, say what to do when the script fails: show the message, then go on with the entry and the walk.

### F6: `/jam:review --fix` has no permission to run `draft.sh`
- severity: **nit**
- location: claude-plugin/skills/review/SKILL.md:6
- source: **independent-reviewer, requirements-reviewer**

`/jam:review --fix` follows the **Done** section of `claude-plugin/skills/take/SKILL.md`, which now runs `draft.sh`. `README.md:849` lists it as a command that saves the draft. The change adds `Bash(*/scripts/draft.sh *)` to `take`, `resume` and `finalize-session`, but not to `review`. So `/jam:review --fix -a` can wait on a permission prompt at the end of the run. The same gap is in `codex-plugin/skills/review/SKILL.md:4`. It is a nit because the list also leaves out `gh pr view`, which the same section runs.

**Suggested fix:** Add `Bash(*/scripts/draft.sh *)` to `allowed-tools` of `review` in the Claude and Codex plugins.

### F7: `state.md` does not name `/jam:gh-pr-create` as a writer of `pr.md`
- severity: **nit**
- location: claude-plugin/skills/take/state.md:235
- source: **requirements-reviewer**

Line 235 names only `/jam:take` and `/jam:finalize-session` as writers of the session's `pr.md`. Line 94 says that a vibe session gets `pr.md` only from `/jam:finalize-session`. `/jam:gh-pr-create` now writes it in both cases. It also reads this file for the format, so the agent meets a rule that contradicts its own step. The copies in the other three plugins have the same lines.

**Suggested fix:** Add `/jam:gh-pr-create` to lines 94 and 235, in all four plugins.

## Dropped

- F1: `/jam:gh-pr-create` gives a dead link when the branch lives on a fork (`claude-plugin/commands/gh-pr-create.md:21`, should-fix, requirements-reviewer; a question from independent-reviewer): fails rule 3: `/jam:take`, `/jam:finalize-session` and `prDraftUrl` in `app/core/dashboard/dashboard.html:1963` also build the link without the owner of the head branch. The push check at `gh-pr-create.md:67` is new, but it follows the same convention: it looks for the branch in the repo that the link names. See Q2.
- F2: After `/jam:finalize-session`, `/jam:gh-pr-create` leaves the Open PR button on the old draft (`claude-plugin/commands/gh-pr-create.md:50`, should-fix, requirements-reviewer; a question from independent-reviewer): fails rule 3: the code confirms the behaviour, but `/jam:finalize-session` does the same. Without a live session, it drafts again and skips the session's `pr.md` (`finalize-session/SKILL.md:148`). It did so before this change. See Q3.

## Open questions

- Q1 (F4): Should a redraft in `/jam:finalize-session` keep the text you edited by hand or steered with `/jam:gh-pr-create`? `README.md:849` says "A new draft replaces it". The same happens on a branch with no live session.
- Q2 (F1): Are forks out of scope? With an `upstream` remote and the branch pushed to a fork at `origin`, `/jam:gh-pr-create` links to a branch that the upstream repo does not hold. It also asks for a push that already happened. `claude-plugin/skills/take/feedback.md:26` does handle a head repo on a fork.
- Q3 (F2): After `/jam:finalize-session`, should `/jam:gh-pr-create` also update the `pr.md` of the finalized session? Today the draft file and the link hold the new draft, and the Open PR button opens the old one. The command does not say that it skipped the session's copy.
- Q4: Should `/jam:just-vibe` draft the PR when it finishes? It drafts none today, and it did not before this change. (Set aside by requirements-reviewer.)
- Q5: Should the Open PR button also leave out the body when the link is over 8000 bytes? `draft.sh` does, but the button has no limit. That code predates this change. (Set aside by requirements-reviewer.)
- Q6: Should `/jam:gh-pr-create` handle a local base branch that is behind the remote? `git log {base}..HEAD` then also lists commits that are already on the remote base, and the draft can describe them. `/jam:take` and `/jam:finalize-session` use the same convention. (Set aside by requirements-reviewer.)
- Q7: Should `draft.sh dir` handle an existing `.jam-factory/.gitignore` that does not ignore `drafts/`? It leaves the file as it is, so the drafts show up in `git status`. `app/core/src/server/notes.rs` and `claude-plugin/scripts/stack.sh` do the same. (Set aside by requirements-reviewer.)
