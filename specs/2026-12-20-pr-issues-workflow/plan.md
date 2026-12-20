# Plan: open GitHub after a review submit, and draft new PRs

**Goal:** Jam Board opens a posted review on GitHub. The factory drafts PRs into the session's `pr.md`. The terminal and Jam Board both offer a link to GitHub's prefilled new-PR form.

**Architecture:** The agent writes `pr.md` with the `jam-factory` tools. `commit_session` skips it. The repos reply carries `prEnabled`. The dashboard parses `pr.md`, builds the compare URL and shows an Open PR button. The skills document and write the file.

**Checks:** run `just check` and `just test` in `app/` for every task that touches `app/`.

### Task 1: commit_session skips the session's pr.md

**Files:** `app/store/src/commit.rs`

- Exclude the session-root `pr.md` from the Markdown files that `commit_session` copies into `{specDir}`. A `pr.md` in a subfolder (e.g. `round-1/pr.md`) is not excluded.
- Update the tool description of `commit_session` in `app/mcp/src/tools.rs` if it lists what gets committed.

**Tests:**
- A session holding `spec.md` and `pr.md` commits `spec.md` and not `pr.md`.

### Task 2: the repos reply carries prEnabled

**Files:** `app/core/src/server/repos.rs` (and `app/store/src/root.rs` only if `RepoEntry` lacks an accessor)

- Each listed repo gets `prEnabled`, a boolean: the `repos` entry's value, or `true` without an entry or without the key. Follow how `github` and `specDir` reach the reply (`RepoList` trait, `with_config`).

**Tests:**
- A repo with `"prEnabled": false` lists `prEnabled: false`.
- A repo without the key, and a repo without a `repos` entry, list `prEnabled: true`.

### Task 3: Jam Board opens the posted review on GitHub

**Files:** `app/core/dashboard/dashboard.html`, `app/core/dashboard/dashboard.test.cjs`

- In `submitRound`, after `ask` confirms, open a blank tab with `window.open('', '_blank')` before the fetch. Keep a handle.
- On a 200 reply, read the JSON `url`. When it starts with `https://`, set the tab's `location` to it. Otherwise close the tab.
- On any failure, including the `Posted …, but could not write submitted.md` reply, close the tab. Keep the current `tell` messages.
- When `window.open` returns null (blocked), skip the tab handling and keep the current behaviour.

**Tests:**
- Extract the choice of the URL to open into a pure function (e.g. `postedReviewUrl(status, body)`), and test it: a 200 with an `https://` URL gives the URL; a non-`https` URL, a non-200 or bad JSON gives null.

### Task 4: Jam Board shows an Open PR button for a drafted PR

**Files:** `app/core/dashboard/dashboard.html`, `app/core/dashboard/dashboard.test.cjs`

- Add `parsePrDraft(text)`: returns `{ title, description }` from a `pr.md` text, or null when the `- title:` line or the `## Description` line is missing. The title is the text after `- title: ` on the first such line before `## Description`. The description is everything after the `## Description` line and one blank line, to the end of the file.
- Add `prDraftUrl(repo, session, draft)`: `https://github.com/{github}/compare/{base}...{branch}?expand=1&title={title}&body={description}`. `{github}` comes from `githubOwnerName(repo)`. `{base}` is `session.base`. `{branch}` is `session.branch`, the full name. Percent-encode each path segment and query value. Return null without a base or a branch.
- In the viewer head of a build or vibe session, show an **Open PR** button when all hold:
  - the session's files include `pr.md`, and it parses;
  - the session's repo has `prEnabled` not `false`;
  - the branch has no open PR that Jam Board knows of (`worktreePr`).
- The button opens the URL in a new tab with `openGithub`. Style it like the Submit button. Its title is `Open the PR form on GitHub`.
- Load `pr.md` with the session's files, in the same render pass that loads `submitted.md`. Do not refetch it when unchanged.

**Tests:**
- `parsePrDraft`: a full file; a missing title line; a missing description heading; a multi-line description with Markdown.
- `prDraftUrl`: encodes spaces, `&`, `#`, newlines and a branch with `/`; uses the repo's `github`; falls back to `org/repo`; null without a base.
- The button decision, as a pure function (e.g. `showOpenPr(session, repo, files, openPr)`): true only when all three conditions hold; false for a review session.

### Task 5: the skills draft the PR into pr.md

**Files:**
- `claude-plugin/skills/take/SKILL.md`, `claude-plugin/skills/take/state.md`, `claude-plugin/skills/finalize-session/SKILL.md`
- The same three files in `codex-plugin/`, `gemini-plugin/` and `antigravity-plugin/`. Keep each plugin's own tool names and question wording.
- `README.md`, `GLOSSARY.md`

**Changes:**

1. `state.md`: add `pr.md` to the layout and a `## pr.md` section with its format, as the spec gives it: `# PR: {id}`, a blank line, `- title: {title}`, a blank line, `## Description`, a blank line, the description. Say that the title is one line, that the description runs to the end of the file, and that `commit_session` never commits it.
2. `take/SKILL.md`, **Done**: before showing the summary, call `repo_config` with `org` and `repo`. When `prEnabled` is `true` or absent (`not_found` counts as absent), draft the PR and save it as `pr.md`: create it with `write_file`, or replace it with `write_file` and `expected_version` when it exists. Draft as the drafting rules say: the title follows `git log --format=%s -20 {base}`; the description is short and holds what the change does, the design decisions and assumptions from `spec.md`, and the deferred entries left with their issues. Then show the title, the description and the PR link. Ask nothing. Add the PR link format: `https://github.com/{github}/compare/{base}...{branch}?expand=1&title={title}&body={description}`, with `{github}` from `repo_config`, or `{org}/{repo}`, and each value percent-encoded. Add `repo_config` to the tools the skill uses, if its frontmatter lists them.
3. `finalize-session/SKILL.md`, **PR description**:
   - Track in **Deferred walk** whether the walk covered at least one entry.
   - Walk covered an entry: redraft. The description adds each deferred entry I kept or turned into an issue, with the reason we deferred it.
   - Walk skipped or nothing to cover, and `pr.md` exists: reuse it.
   - No `pr.md`: draft it.
   - Show the title, the description and the PR link in full. Ask me to approve it or ask for changes. Apply changes until I approve.
   - With a live session, save the approved draft to `pr.md` with `write_file`. Without one, skip the save.
   - End with the PR link on its own line. Tell me to push the branch, then open the link.
   - Remove every mention of `.nogit/pr-description.yaml` and the YAML format. Keep **Write** out of `allowed-tools` if nothing else needs it.
   - Update the description in the frontmatter.
   - Order: **Finalize** runs `finalize_session` before **PR description**. The tools accept writes to a finalized session, so **PR description** saves `pr.md` after it.
4. `README.md`: replace the `.nogit/pr-description.yaml` mentions (lines near 480, 744 and 782) with `pr.md` in the session, the PR link and Jam Board's Open PR button. Mention that Jam Board opens a posted review on GitHub.
5. `GLOSSARY.md`: add **PR draft** under the section that holds **PR setting**: "The PR title and description the factory writes to a session's `pr.md` when the branch goes through a PR. The terminal and Jam Board open GitHub's new-PR form filled with it."

**Tests:** none run for Markdown. Check that every plugin copy holds the change, and that no `pr-description.yaml` mention is left outside `specs/`.
