# Deferred: session-20261205-1757-1609328

### E1: Only the Claude plugin's Done step tells the user to post with Submit
- round: 1 (F4)
- location: claude-plugin/skills/review/SKILL.md:173
- issue: none

The change adds "Tell me to post the comment with Submit on Jam Board." to the Claude review skill only. The Done steps in codex-plugin/skills/review/SKILL.md, gemini-plugin/skills/review/SKILL.md and antigravity-plugin/skills/review/SKILL.md do not get the line. Codex, Gemini and Antigravity users are never told about Submit.

**Suggested fix:** Add the same line to the Done step of the other three review skills.

### E2: Commit abc94b4 says a later round reads `submitted.md`, but nothing reads it
- round: 1 (F5)
- location: commit abc94b4 (message body)
- issue: none

The message says "A later round reads this file to tell our findings apart from other reviewers' findings." At `f4ad6e9`, no skill reads `submitted.md`. Someone who reads the log will look for a reader that does not exist.

**Suggested fix:** When squashing, drop the sentence or state it as the file's purpose for a later change.

### E3: Should the post pin the PR's repo instead of letting gh pick it?
- round: 1 (Q2)
- location: app/core/src/server/submit.rs (the `gh api` call)
- issue: none

`gh api repos/{owner}/{repo}/pulls/N/reviews` resolves the repo from the worktree's remotes. The session records no PR repo or URL. If that remote, or `gh repo set-default`, picks a repo other than the PR's base repo, the review lands on another repo's PR #N. `fetch-comments.sh` resolves the repo the same way.

**Suggested fix:** Pin the repo, from the PR URL in `request.md` or with `GH_REPO`.

### E4: Should the post attach the review to the commit the round reviewed?
- round: 1 (Q3)
- location: app/core/src/server/submit.rs (the `gh api` call)
- issue: none

The review attaches to the PR's latest commit, not to the head the round reviewed. If the author pushes between the review and the click, GitHub records the review against commits it never covered. Passing `commit_id` fails with 422 after a force-push.

**Suggested fix:** Pass `commit_id` from `reviewedHead`, and fall back to no `commit_id` on a 422.
