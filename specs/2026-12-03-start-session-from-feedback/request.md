# Request: session-20261203-0954-53f4b05

- source: description

In some occassions I want to run /jam:feedback on a worktree/branch that doesn't have a session. 
Then I get something similar to this:

⏺ The branch model-call-context-prior-decisions has no live build session in akka/runtime, so I stopped without changing anything.

  The only session with that branch name is in the sdk repo, under the sdk worktree: akka/sdk session session-20261130-1716-d0e88344a. Its stage is
  done. Run /jam:feedback from the sdk worktree to import feedback for the sdk PR.

  To track the runtime PR, start a session in this worktree with /jam:take.

It should be possible to start a new session to accomodate the feedback. 
Same for a /jam:review (with or withouth --fix)

## Clarifications

- Q: When `/jam:feedback` runs on a branch with no live session, what kind of session should it start?
  A: A vibe session at stage `done`, round 0, with `request.md` from the PR. Feedback import is allowed in vibe sessions.
- Q: Which `/jam:review` case should change when the branch has no live session?
  A: Always start a vibe session and add the round to it. A review session starts only with an explicit PR number or URL.

## Assumptions

- `/jam:review` with no argument still resumes a live review session on the branch. Only new review sessions need a PR number or URL.
- Without a PR, the vibe session's request is the branch's commit messages, with `source: branch`.
- A vibe session started from the branch holds a `tasks.md` with no task. Triage adds fix tasks from `T1`.
- `/jam:feedback` starts the session only after the fetch finds new feedback, so a failed or empty fetch leaves no session.
- In a vibe session, each fix commit describes its own fix. The first-commit rule applies to build sessions only.
- Jam Board needs no change: a vibe session with rounds already uses the build timeline.
