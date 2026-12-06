# Request: session-20261206-2124-3678e3d

- source: description

# Follow-up review round

## Goal

A later round of a review session first checks the findings we posted in earlier rounds. Then it reviews the PR again for new issues and for issues missed before.

## Decisions

- Our findings are the ones the board posted. Spec 02 records them in `round-N/submitted.md`. Other reviewers' findings are every other PR comment.
- Other reviewers' findings: drop a finding they already report, as step 3 of `claude-plugin/skills/review/submit.md` does today.
- Our findings, fixed in the new commits: the comment lists them as addressed.
- Our findings, declined in an author reply: the comment records the author's reason, and the round does not raise them again.
- Our findings, not fixed and with no reply: the comment asks whether it was an oversight or a deliberate rejection.
- Today step 3 would drop our open findings as "already on the PR". This change handles our findings instead.
- The posted comment stays plain text in one review body. An agent reads it too.

## Open questions

- What does the second pass review: only the commits since `reviewedHead`, or the whole PR? Finding issues missed before suggests the whole PR, at a higher cost.
- How does the comment lay out the follow-up? For example: addressed, declined with the reason, open with the question, then the new findings.
- How does the round match an author reply to a finding, given that everything sits in one review body?
- Is this a change to `/jam:review`, or a new skill?
- Do rounds on my own build or vibe sessions get it? They post nothing to GitHub.
