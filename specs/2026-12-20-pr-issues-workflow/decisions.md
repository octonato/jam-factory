# Dismissed: session-20261220-1317-c40c5b9

### D1: Should Open PR stay hidden once the branch has a PR in any state?
- round: 1 (Q3)
- location: README.md:481

Should Open PR stay hidden once the branch has a PR in any state? README.md:481 says "until the branch has an open PR".

**Reason:** per check: answered by T6, which hides the button once the branch has a PR in any state.

### D2: Save deferral reasons in deferred.md, or redraft on reviewed entries?
- round: 1 (Q4)
- location: claude-plugin/skills/finalize-session/SKILL.md:121

Should finalize save each deferral reason in `deferred.md`, or redraft whenever `deferred.md` holds a reviewed entry?

**Reason:** per check: answered by T7, which saves a `- reason:` line and redrafts when one exists.

### D3: On a branch with a PR, refresh pr.md or skip the draft?
- round: 1 (Q5)
- location: claude-plugin/skills/take/SKILL.md:231

On a branch with an open PR, should take's Done still refresh `pr.md` and only drop the link, or skip the draft entirely? Should a review session ever get a `pr.md`?

**Reason:** per check: answered by T8, which skips the draft for review sessions and for branches with a PR.

### D4: Open PR shows before the branch is pushed
- round: 1 (Q8)
- location: app/core/dashboard/dashboard.html (showOpenPr)

The button shows from the end of `/jam:take`, before the user pushes. It then opens a compare page for a branch GitHub does not have.

**Reason:** per assessment: the requested flow has the user push first, then press the button. GitHub's page says when the branch is missing.
