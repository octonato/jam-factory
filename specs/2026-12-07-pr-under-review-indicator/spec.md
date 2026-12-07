# Keep submitted review indicators through new activity

## Problem
Submitting a PR review currently leaves no lasting indication of the review. The board only notifies about commits beyond the local worktree and cannot flag new PR comments.

## Intended behaviour
- After a review is successfully submitted in Jam Board, show a green notification dot on its PR row and worktree card. Archived review sessions still count, including after server restart.
- New commits or comments after submission or dismissal turn the dot red. A branch refresh alone must not acknowledge post-review activity.
- A red dot keeps the existing review and dismiss actions. Dismissal acknowledges current activity and restores green when the PR has a submitted review; later commits or comments turn it red again.
- Successfully submitting a later review acknowledges the activity and restores green. Starting or finishing an unsubmitted review does not acknowledge it. The submitted review itself must not trigger a new red dot.
- Continue showing aggregate red notifications on repo tiles only for outstanding activity; green dots describe individual reviewed PRs.
- Preserve pre-submission commit notifications and safe failure behaviour. Failed polling or failed submission must not falsely acknowledge activity. Existing stored watches remain readable.
- Closed/merged PRs and removed worktrees keep existing lifecycle handling.

## Assumptions
- Submitted means a review posted through Jam Board, as recorded by its submitted round; GitHub reviews by arbitrary users are not proof that this user reviewed the PR.
- Comments include PR discussion comments, inline review comments, and submitted review comments. New comment creation is sufficient; unrelated PR metadata changes do not count.
- The persistent indicator applies while the PR has its existing linked worktree. No new checkout or tracking lifecycle is introduced.
- Existing GitHub polling cadence applies. Use the existing red-dot styling and a matching green style, with explanatory titles and no dismiss action on green.

## Verification
Exercise submission → green → commit/comment → red → dismissal → green → later activity → red → resubmission → green, including archived reviews, restart, comment-only changes, failed polls, no submitted review, and local branch refresh. Run Rust build/tests, dashboard tests, formatter and clippy. Update the glossary definitions of Watch and Notification dot.

## Commit
feat(board): keep review dots green until new PR activity

Keep submitted reviews visible even after archiving. Track commits and comments since the latest submission or dismissal, and show green or red dots to distinguish reviewed PRs from activity needing attention.
