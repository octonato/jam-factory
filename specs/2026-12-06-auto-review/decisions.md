# Dismissed: session-20261205-1757-1609328

### D1: The Comment node of a posted round has no link to the review on GitHub
- round: 1 (F1)
- location: app/core/dashboard/dashboard.html:3824

Both reviewers quote the requirement: a posted round shows when it was posted and a link to the review on GitHub, "in the viewer and on the round's Comment node". The viewer head has both. The Comment node gets only the note `posted {time}` and a `submitted` button that opens the local `round-N/submitted.md`.

**Reason:** per check: `spec.md`, **A posted round**, says "The round's Comment node gets the note `posted {time}` and a `submitted` link that opens `round-N/submitted.md`." The GitHub link belongs to the viewer head only. The code and the README match the spec.

### D2: Is the `submitted` file link the intended reading of the Comment node requirement?
- round: 1 (Q1)
- location: app/core/dashboard/dashboard.html:3824

Is the `submitted` file link the intended reading of "a link to the review on GitHub ... on the round's Comment node"? If it is, update the requirement. If not, F1 stands.

**Reason:** per check: `spec.md`, **A posted round**, answers it. The Comment node gets a `submitted` link to the local file. See D1.
