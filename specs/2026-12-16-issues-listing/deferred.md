# Deferred: session-20261216-1814-2407750

### E1: When should the Issues tab list again after a failure?
- round: 1 (Q1)
- location: app/tui/src/app.rs:801
- issue: none
- reviewed: yes

After a failed issue listing, should the Issues tab list again when the user shows it again, or only on Enter on a main line?

**Suggested fix:** none given. T7 lists again on a later show of the tab and on Enter.

### E3: Branch history holds a slug change and its revert
- round: 1 (Q3)
- location: PR-wide
- issue: none
- reviewed: yes

Commit fc27165 changes `slug` and says the Desktop issue view gets the new names. Commit 8aef2cf reverts that change. Do you plan to squash the branch, so the history does not hold a Desktop change and its revert?

**Suggested fix:** none given.
