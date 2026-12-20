# Tasks: session-20261220-1317-c40c5b9

### T1: commit_session skips the session's pr.md
- source: plan task 1
- status: done
- commit: .@7c3d507

**Files:** `app/store/src/commit.rs`

- Exclude the session-root `pr.md` from the Markdown files that `commit_session` copies into `{specDir}`. A `pr.md` in a subfolder (e.g. `round-1/pr.md`) is not excluded.
- Update the tool description of `commit_session` in `app/mcp/src/tools.rs` if it lists what gets committed.

**Tests:**
- A session holding `spec.md` and `pr.md` commits `spec.md` and not `pr.md`.

**Checks:** run `just check` and `just test` in `app/`.

### T2: the repos reply carries prEnabled
- source: plan task 2
- status: done
- commit: .@923f39e

**Files:** `app/core/src/server/repos.rs` (and `app/store/src/root.rs` only if `RepoEntry` lacks an accessor)

- Each listed repo gets `prEnabled`, a boolean: the `repos` entry's value, or `true` without an entry or without the key. Follow how `github` and `specDir` reach the reply (`RepoList` trait, `with_config`).

**Tests:**
- A repo with `"prEnabled": false` lists `prEnabled: false`.
- A repo without the key, and a repo without a `repos` entry, list `prEnabled: true`.

**Checks:** run `just check` and `just test` in `app/`.

### T3: Jam Board opens the posted review on GitHub
- source: plan task 3
- status: done
- commit: .@26115a4

**Files:** `app/core/dashboard/dashboard.html`, `app/core/dashboard/dashboard.test.cjs`

- In `submitRound`, after `ask` confirms, open a blank tab with `window.open('', '_blank')` before the fetch. Keep a handle.
- On a 200 reply, read the JSON `url`. When it starts with `https://`, set the tab's `location` to it. Otherwise close the tab.
- On any failure, including the `Posted …, but could not write submitted.md` reply, close the tab. Keep the current `tell` messages.
- When `window.open` returns null (blocked), skip the tab handling and keep the current behaviour.

**Tests:**
- Extract the choice of the URL to open into a pure function (e.g. `postedReviewUrl(status, body)`), and test it: a 200 with an `https://` URL gives the URL; a non-`https` URL, a non-200 or bad JSON gives null.

**Checks:** run `just check` and `just test` in `app/`.

### T4: Jam Board shows an Open PR button for a drafted PR
- source: plan task 4
- status: done
- commit: .@cd3eb2c

**Files:** `app/core/dashboard/dashboard.html`, `app/core/dashboard/dashboard.test.cjs`

- Add `parsePrDraft(text)`: returns `{ title, description }` from a `pr.md` text, or null when the `- title:` line or the `## Description` line is missing. The title is the text after `- title: ` on the first such line before `## Description`. The description is everything after the `## Description` line and one blank line, to the end of the file.
- Add `prDraftUrl(repo, session, draft)`: `https://github.com/{github}/compare/{base}...{branch}?expand=1&title={title}&body={description}`. `{github}` comes from `githubOwnerName(repo)`. `{base}` is `session.base`. `{branch}` is `session.branch`, the full name. Percent-encode each path segment and query value. Return null without a base or a branch.
- In the viewer head of a build or vibe session, show an **Open PR** button when all hold:
  - the session's files include `pr.md`, and it parses;
  - the session's repo has `prEnabled` not `false` (the repos reply carries `prEnabled` after T2);
  - the branch has no open PR that Jam Board knows of (`worktreePr`).
- The button opens the URL in a new tab with `openGithub`. Style it like the Submit button. Its title is `Open the PR form on GitHub`.
- Load `pr.md` with the session's files, in the same render pass that loads `submitted.md`. Do not refetch it when unchanged.

**Tests:**
- `parsePrDraft`: a full file; a missing title line; a missing description heading; a multi-line description with Markdown.
- `prDraftUrl`: encodes spaces, `&`, `#`, newlines and a branch with `/`; uses the repo's `github`; falls back to `org/repo`; null without a base.
- The button decision, as a pure function (e.g. `showOpenPr(session, repo, files, openPr)`): true only when all three conditions hold; false for a review session.

**Checks:** run `just check` and `just test` in `app/`.

### T5: the skills draft the PR into pr.md
- source: plan task 5
- status: done
- commit: .@dff72f0

**Files:**
- `claude-plugin/skills/take/SKILL.md`, `claude-plugin/skills/take/state.md`, `claude-plugin/skills/finalize-session/SKILL.md`
- The same three files in `codex-plugin/`, `gemini-plugin/` and `antigravity-plugin/`. Keep each plugin's own tool names and question wording.
- `README.md`, `GLOSSARY.md`

**Changes:**

1. `state.md`: add `pr.md` to the layout and a `## pr.md` section with its format: `# PR: {id}`, a blank line, `- title: {title}`, a blank line, `## Description`, a blank line, the description. Say that the title is one line, that the description runs to the end of the file, and that `commit_session` never commits it.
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

### T6: Open PR comes back after the branch's PR is merged or closed
- source: round 1 F1
- status: done
- commit: .@3d555fb

**Problem:** `showOpenPr` hides the button only when `worktreePr` finds an open PR for the branch. `worktreePr` reads `api/prs`, which lists open PRs only. Once the branch's PR is merged or closed, a session that holds `pr.md` shows Open PR again. Finalized sessions stay on the bar. For a squash-merged branch, GitHub's compare form still offers Create, so one click can open a duplicate PR.

**Location:** `app/core/dashboard/dashboard.html:4138` (`showOpenPr`), `:4146` (`loadPrForm`); `README.md:481`.

**Suggested fix:** Also hide the button when `worktreePrUrl` holds a PR URL for this worktree. The page already fetches the branch's PR in any state into `worktreePrUrl` (dashboard.html:2077). The button shows only while the branch has no PR in any state. Add a test with a merged PR (`api/prs` returns `[]`, `api/worktrees/pr` returns a PR URL → no button). Update README.md:481 to say the button hides once the branch has a PR in any state.

**Checks:** run `just check` and `just test` in `app/`, through the mise shims: `env PATH=/home/renato.guest/.local/share/mise/shims:/usr/bin:/bin just --justfile app/justfile test`.

### T7: Finalize loses the deferral reasons when the walk stops on `Fix`
- source: round 1 F2
- status: done
- commit: .@62da6de

**Problem:** The redraft rule in `/jam:finalize-session` rests on a flag that lives only in the current run. The reason for deferring an entry is saved nowhere: `Keep` and `Issue` only add `- reviewed: yes`. If the walk ends on a `Fix`, the skill stops before **PR description**. `/jam:resume` then reaches take's **Done**, which redrafts `pr.md` without reasons. On the next finalize, the walk has nothing to cover, so it reuses that draft. The PR description never says why the kept entries were deferred.

**Location:** `claude-plugin/skills/finalize-session/SKILL.md:121 (121-124)`, with `:71` and `:82`; `claude-plugin/skills/take/state.md:200` (`deferred.md` format); `claude-plugin/skills/take/SKILL.md` (**PR draft**). The codex, gemini and antigravity copies hold the same text.

**Fix:**
- `state.md`, `deferred.md` format: add an optional `- reason: {text}` line after `- reviewed: yes`. It holds why I kept the entry deferred or turned it into an issue.
- `finalize-session/SKILL.md`, **Record a decision**: on `Keep` and `Issue`, also add `- reason:` with my reason. If I gave none, use your assessment and say so: `per assessment: {reason}`.
- Drafting rules, in both take's **PR draft** and finalize's **PR description**: for each deferred entry with a `- reason:` line, the description gives that reason.
- Finalize's draft choice: redraft when the walk covered an entry in this run, or when `deferred.md` holds an entry with a `- reason:` line that `pr.md` does not yet reflect. The simple rule is fine: redraft whenever `deferred.md` holds any entry with `- reason:`. Reuse `pr.md` otherwise. Drop the in-run flag if the file rule covers it.
- Apply it in all four plugin copies, keeping each plugin's tool names.

### T8: take's Done drafts a new PR on branches that already have a PR
- source: round 1 F3
- status: done
- commit: .@b9c24cc

**Problem:** Step 2 of take's **Done** writes `pr.md`, and step 3 shows a new-PR link, whenever `prEnabled` is not `false`. Neither checks the session's flow or whether the branch already has a PR. `/jam:feedback` (`claude-plugin/skills/feedback/SKILL.md:72`), `/jam:review --fix` on a build or vibe session (`claude-plugin/skills/review/SKILL.md:77`) and a review session's Fix (`review/SKILL.md:189`) all end in this section. So a feedback run on a branch with open PR #42 shows a new-PR link for that branch. A review session writes `pr.md` and offers a new PR for a coworker's branch.

**Location:** `claude-plugin/skills/take/SKILL.md:231` (Done steps 1-3). The codex, gemini and antigravity copies have the same step.

**Fix:**
- Skip the PR draft for `flow: review`.
- For build and vibe sessions, before drafting, run `gh pr view --json state,url` on the current branch. When it reports a PR in any state, skip the draft and the link. Tell me the PR's URL in one line instead. When `gh` fails or finds no PR, draft as now.
- Add `Bash(gh pr view *)` to take's `allowed-tools` if the frontmatter lists them.
- Apply it in all four plugin copies.
