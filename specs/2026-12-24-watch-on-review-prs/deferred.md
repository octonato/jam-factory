# Deferred: session-20261224-1732-c76cb01

### E1: Two README bullets describe Claude Code behaviour as general
- round: 1 (F10)
- location: README.md:575
- issue: none

The `verify` bullet says the factory moves the branch to the PR head. The `submit` bullet says it carries over an unposted comment. The Codex, Gemini and Antigravity skills still run `git pull --ff-only` and carry over nothing. A Codex user who trusts the second bullet starts a new round and can no longer post the last comment.

**Suggested fix:** Add "In Claude Code" to the two new parts, as the `done` bullet does.

### E2: The stack legend no longer fits on terminals of 133 to 152 columns
- round: 1 (F11)
- location: app/tui/src/ui.rs:840
- issue: none

The new `▲ review to submit` label widens the full legend from 133 to 153 columns, borders included. On a narrower terminal, the end of the stack legend, such as `… waits for parent`, is cut off. The test `the_legend_lists_the_stack_marks_only_with_a_stack` (ui.rs:2807) moved from a 140-column to a 160-column screen, so it no longer shows this.

**Suggested fix:** Shorten the labels until the full legend fits in 140 columns, such as `▲ to submit`, and move the test back to the 140-column screen.

### E3: Nobody tested the wait with Claude Code's sandbox on
- round: 1 (Q5)
- location: claude-plugin/skills/review/SKILL.md:206
- issue: none

T9 makes the wait command leave the sandbox. Nobody tested it in Claude Code's own sandbox.

**Suggested fix:** Run one wait with the sandbox on.

### E4: The wait says nothing when the server cannot reach GitHub
- round: 1 (Q6)
- location: app/core/src/server/watch.rs:731
- issue: none

When the server cannot reach GitHub, such as after an expired `gh` login, `/api/watch` still replies 200 with the old head. The wait then runs on with no message.

**Suggested fix:** Report the time of the last successful poll in `/api/watch`, and let the script end as `unavailable` when it is too old.

### E5: `r` in Jam Board can start a second session on the same round
- round: 1 (Q7)
- location: app/tui/src/actions.rs:29
- issue: none

`r` starts a new `claude /jam:review`. When the waiting session already runs the round, the new session finds stage `verify` and resumes it. Two sessions could then write rounds of the same review. Nobody reproduced this.

**Suggested fix:** Before `r` starts a session, check whether the review session is between `verify` and `submit`, and ask first.

### E6: A force-push that only removes commits starts no round
- round: 1 (Q8)
- location: claude-plugin/skills/review/wait-for-push.sh
- issue: none

The reviewed commit already holds the new head, so the script does not report a push. The request asks for new commits only.

**Suggested fix:** None, if this is the behaviour you want.

### E7: The magenta mark hides the orange mark
- round: 1 (Q9)
- location: app/tui/src/ui.rs
- issue: none

You do not see new PR activity on the row until you post the comment. The README documents it.

**Suggested fix:** None, if this is the behaviour you want.

### E8: A push takes up to about 5 minutes to start a round
- round: 1 (Q10)
- location: app/core/src/server/watch.rs
- issue: none

The server polls GitHub every 5 minutes. The interval predates the change, and the README documents the delay.

**Suggested fix:** None, if the delay is fine for you.

### E9: Codex, Gemini and Antigravity do not wait
- round: 1 (Q11)
- location: claude-plugin/skills/review/SKILL.md
- issue: none

Only the Claude Code plugin waits for a push. The request names the running Claude Code agent.

**Suggested fix:** Port the wait to an assistant when it can run a task in the background and wake up on its end.

### E10: A failed `list_files` call can clear the magenta mark for 5 seconds
- round: 1 (Q12)
- location: app/core/src/server/watch.rs:1046
- issue: none

The next scan, 5 seconds later, brings the mark back.

**Suggested fix:** Keep the last known value when the call fails.

### E11: An unposted comment is lost when `--fix` continues an interrupted Submit
- round: 1 (found while fixing F8 and F9 in T10)
- location: claude-plugin/skills/review/submit.md
- issue: none

A round stops after step 2 of `submit.md` wrote the comment and before step 3 carried over the old blocks. You then continue it with `/jam:review --fix`, which skips Submit. The round keeps a comment without the old blocks. The next round takes that comment as the last one and never reads the older unposted one.

**Suggested fix:** Run step 3 before step 2 writes the file, and write the whole comment once.
