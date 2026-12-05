# Request: session-20261205-1757-1609328

- source: description

# Submit a review round from the board

## Goal

Post a review round's comment on the PR with one click. Today I copy `round-N/submit.md` and paste it on GitHub.

## Decisions

- The board posts it itself. No agent is involved.
- It posts one GitHub review, with the whole comment in the body, as a plain comment. It does not request changes. The command is `gh pr review {pr} --comment --body-file <file>`.
- The body is the line `🤖 says:`, a blank line, then `round-N/submit.md` as it stands.
- It applies to review sessions (`flow: review`) whose round has a `submit.md`.
- The board records what it posted in the round folder, for example `round-N/submitted.md`. The record holds the posted body, the time and the review URL. Spec 06 reads it to tell our findings apart from other reviewers' findings.

## Open questions

- Where does the Submit button live: in the viewer of the Comment node, or in the session strip?
- Should the board ask me to confirm before it posts?
- What does a submitted round look like on the session timeline?
- Can I post a round again after it was posted? My guess is no: the board shows it as submitted.
- `submit.md` may start with `(duplicates removed)`. Should the board strip that line before it posts?
- Is `🤖 says:` the right wording?
