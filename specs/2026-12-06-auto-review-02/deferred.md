# Deferred: session-20261206-0900-43fb45d

### E1: Every `gh api` failure reads as "commits GitHub does not have"
- round: 1 (F5)
- location: app/core/src/server/refresh.rs:165
- issue: none

Any error from `gh api` gives the 409 "fix has commits GitHub does not have. A reset would lose them." A rate limit, an auth or SSO error, or a network failure gets the same message. The refusal is safe, but the message is false. Only the appended stderr shows the real cause.

**Suggested fix:** Give this refusal only on "No commit found" (HTTP 422 or 404). Return other errors as 500 with the raw message.

### E2: Is the `FETCH_HEAD` window accepted?
- round: 1 (Q1)
- location: app/core/src/server/refresh.rs:136 (136-140)
- issue: none

refresh.rs reads the PR head from `FETCH_HEAD`, which any other fetch in the worktree can overwrite. Is that window accepted, or should the refresh cross-check the sha against `headRefOid`?

**Suggested fix:** none; T7 adds the `headRefOid` cross-check.

### E3: The refresh lock has no timeout
- round: 1 (Q2)
- location: app/core/src/server/refresh.rs:37
- issue: none

`REFRESH_LOCK` is held across `git fetch`, `gh pr view` and `gh api`, with no timeout. If one of them hangs, every later refresh blocks, and the card spinner runs until the server restarts. Is that acceptable for the planned auto-review caller? `SUBMIT_LOCK` in app/core/src/server/submit.rs:88 also holds its lock across a `gh` call.

**Suggested fix:** none given.

### E4: `Failure` carries HTTP statuses
- round: 1 (Q3)
- location: app/core/src/server/refresh.rs:57
- issue: none

`Failure` carries an HTTP status, 409 or 500, while `refresh_branch` is `pub` for non-HTTP callers. Is that intended?

**Suggested fix:** none given.

### E5: A refresh with `reset --keep` may leave a dirty worktree
- round: 1 (Q4)
- location: app/core/src/server/refresh.rs:171
- issue: none

With `git reset --keep`, an edit to a file that the new head does not change survives. The refresh then succeeds and leaves a dirty worktree at the PR head. Should the refresh accept that, or refuse any change written during the refresh?

**Suggested fix:** none given.

### E6: Read the branch from HEAD, or keep the argument?
- round: 1 (Q5)
- location: app/core/src/server/refresh.rs:180
- issue: none

Should `refresh_branch` read the branch from HEAD itself and drop the `branch` argument, or keep the argument and refuse on a mismatch?

**Suggested fix:** none; T8 keeps the argument and refuses on a mismatch.
