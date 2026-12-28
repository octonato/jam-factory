# Deferred: session-20261224-1806-c76cb01

### E1: A script failure in the deferred walk says "stop"
- round: 1 (F5)
- location: claude-plugin/skills/finalize-session/SKILL.md:93
- issue: none

The `Issue` choice now follows `claude-plugin/commands/gh-issue-create.md` as a whole. Lines 42 and 54 of that file say to show the message and stop when `draft.sh` fails. Read literally, this ends the walk before the skill marks the entry and finalizes the session. The **PR description** section handles the same failure with "tell me its message in one line and go on" (line 146). The other three plugins have the same text.

**Suggested fix:** In the `Issue` choice, say what to do when the script fails: show the message, then go on with the entry and the walk.

### E2: `/jam:review --fix` has no permission to run `draft.sh`
- round: 1 (F6)
- location: claude-plugin/skills/review/SKILL.md:6
- issue: none

`/jam:review --fix` follows the **Done** section of `claude-plugin/skills/take/SKILL.md`, which now runs `draft.sh`. `README.md:849` lists it as a command that saves the draft. The change adds `Bash(*/scripts/draft.sh *)` to `take`, `resume` and `finalize-session`, but not to `review`. So `/jam:review --fix -a` can wait on a permission prompt at the end of the run. The same gap is in `codex-plugin/skills/review/SKILL.md:4`. It is a nit because the list also leaves out `gh pr view`, which the same section runs.

**Suggested fix:** Add `Bash(*/scripts/draft.sh *)` to `allowed-tools` of `review` in the Claude and Codex plugins.

### E3: `state.md` does not name `/jam:gh-pr-create` as a writer of `pr.md`
- round: 1 (F7)
- location: claude-plugin/skills/take/state.md:235
- issue: none

Line 235 names only `/jam:take` and `/jam:finalize-session` as writers of the session's `pr.md`. Line 94 says that a vibe session gets `pr.md` only from `/jam:finalize-session`. `/jam:gh-pr-create` now writes it in both cases. It also reads this file for the format, so the agent meets a rule that contradicts its own step. The copies in the other three plugins have the same lines.

**Suggested fix:** Add `/jam:gh-pr-create` to lines 94 and 235, in all four plugins.

### E4: Should `/jam:finalize-session` keep the text of the draft file on a branch with no live session?
- round: 1 (Q1)
- location: claude-plugin/skills/finalize-session/SKILL.md:127
- issue: none

T6 keeps the text you edited by hand when a live session redrafts. On a branch with no live session, `/jam:finalize-session` still drafts from the commits and replaces `.jam-factory/drafts/pr.md`. Text you edited by hand or steered with `/jam:gh-pr-create` is lost. `README.md:849` says "A new draft replaces it".

### E5: Are forks out of scope?
- round: 1 (Q2)
- location: claude-plugin/commands/gh-pr-create.md:21
- issue: none

With an `upstream` remote and the branch pushed to a fork at `origin`, `/jam:gh-pr-create` links to a branch that the upstream repo does not hold. It also asks for a push that already happened. `/jam:take`, `/jam:finalize-session` and the Open PR button build the link the same way. `claude-plugin/skills/take/feedback.md:26` does handle a head repo on a fork.

### E6: Should `/jam:gh-pr-create` also update the `pr.md` of a finalized session?
- round: 1 (Q3)
- location: claude-plugin/commands/gh-pr-create.md:50
- issue: none

After `/jam:finalize-session`, the draft file and the link of `/jam:gh-pr-create` hold the new draft, and the Open PR button opens the old one. The command does not say that it skipped the session's copy.

### E7: Should `/jam:just-vibe` draft the PR when it finishes?
- round: 1 (Q4)
- location: PR-wide
- issue: none

It drafts none today, and it did not before this change.

### E8: Should the Open PR button also leave out the body when the link is over 8000 bytes?
- round: 1 (Q5)
- location: app/core/dashboard/dashboard.html (prDraftUrl)
- issue: none

`draft.sh` leaves the body out, but the button has no limit. That code predates this change.

### E9: Should `/jam:gh-pr-create` handle a local base branch that is behind the remote?
- round: 1 (Q6)
- location: claude-plugin/commands/gh-pr-create.md
- issue: none

`git log {base}..HEAD` then also lists commits that are already on the remote base, and the draft can describe them. `/jam:take` and `/jam:finalize-session` use the same convention.

### E10: Should `draft.sh dir` handle an existing `.jam-factory/.gitignore` that does not ignore `drafts/`?
- round: 1 (Q7)
- location: claude-plugin/scripts/draft.sh (drafts_dir)
- issue: none

It leaves the file as it is, so the drafts show up in `git status`. `app/core/src/server/notes.rs` and `claude-plugin/scripts/stack.sh` do the same.
