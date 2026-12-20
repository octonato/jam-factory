# Spec: open GitHub after a review submit, and draft new PRs

## Goal

Cut the manual steps between "the work is done" and "it is on GitHub".

- After Jam Board posts a review round, it opens the posted review on GitHub.
- For a repo whose branches go through a PR, the factory drafts the PR title and description. Both the terminal and Jam Board offer a link that opens GitHub's new-PR form, filled with the draft. I push the branch and click Create myself.

## Goals

1. **Review submit opens GitHub.** When the Submit button of a review round posts the comment and the server replies 200 with the review's `url`, the page opens that URL in a new tab.
2. **PR draft.** When a build session reaches **Done** in `/jam:take` (including through `/jam:resume`), and the repo's `prEnabled` is `true` or absent, the skill drafts a PR title and description and saves them as `pr.md` in the session folder.
3. **Finalize shows the draft and a link.** `/jam:finalize-session`, in the **PR description** step, shows the title, the description and the PR link, instead of writing `.nogit/pr-description.yaml`.
4. **Jam Board's Open PR button.** For a session that holds `pr.md`, in a repo with `prEnabled` true or absent, the session view shows an **Open PR** button. It opens the PR link in a new tab.

## Non-goals

- Pushing the branch, or creating the PR through `gh` or the API. I push and I click Create.
- Drafting the PR from Jam Board. Jam Board only reads `pr.md`.
- Changing the squash-merge path (`prEnabled: false`).
- Drafting in `/jam:just-vibe`. A vibe session gets its draft from `/jam:finalize-session`.

## The PR link

`https://github.com/{github}/compare/{base}...{branch}?expand=1&title={title}&body={description}`

- `{github}` is the repo's `github` (`owner/name`) from its `repos` entry, or `{org}/{repo}` without one.
- `{base}` is the session's `base`. `{branch}` is the full branch name.
- Each path segment and query value is percent-encoded.

## pr.md

A session file, next to `spec.md`:

```markdown
# PR: {session id}

- title: {title}

## Description

{description}
```

- The title is one line.
- The description is everything after the `## Description` line and one blank line, to the end of the file.
- `commit_session` never commits `pr.md`.

## Drafting rules

- The title follows the repo's commit style, from `git log --format=%s -20 {base}`.
- The description is short. It holds what helps a reviewer: what the change does, the design decisions and assumptions from `spec.md` (or `request.md`), and the deferred entries left, with their issues.

## Finalize behaviour

In **PR description**:

- **The deferred walk covered at least one entry**: redraft. The description adds each deferred entry I kept or turned into an issue, with the reason we deferred it.
- **The walk was skipped, or had nothing to cover, and `pr.md` exists**: reuse it.
- **No `pr.md`** (a vibe session, an older session, or no live session): draft it.
- Show the title, the description and the link in full. Ask me to approve or ask for changes. Save the approved draft to `pr.md`, then show the link again as the last line. With no live session, skip the save.
- The other agent plugins' copies of the skill (`codex-plugin`, `gemini-plugin`, `antigravity-plugin`) get the same change.

## Jam Board

- The repos reply adds `prEnabled`, with its default `true`.
- The Open PR button shows in the viewer head of a build or vibe session when the session holds `pr.md`, `prEnabled` is not `false`, and the branch has no open PR that Jam Board knows of.
- Review submit: open a blank tab right after I confirm the post, while the click still counts as a user action. Point it at the review's URL on success. Close it on failure, or when the reply holds no `https://` URL.

## Approach

One approach fits: a draft file in the session, written by the agent, read by both the terminal and Jam Board. Jam Board cannot draft text itself, and a server-launched agent is far heavier than the need.

## Decisions

- `/jam:take`'s **Done** stage drafts the PR, so the Jam Board button works before finalize.
- The draft lives in the session folder, not in the worktree. `.nogit/pr-description.yaml` goes away.
- Finalize redrafts after a deferred walk, to add the deferral reasons. Otherwise it reuses the draft.

## Assumptions

- The file name `pr.md` and its layout, modelled on `submitted.md`.
- `commit_session` skips `pr.md`, since the PR itself carries the text.
- The PR head is a branch of the `{github}` repo. Fork-based PRs (`owner:branch`) are out of scope.
- The button hides when Jam Board knows of an open PR on the branch.
- `GLOSSARY.md` gets a **PR draft** entry.
