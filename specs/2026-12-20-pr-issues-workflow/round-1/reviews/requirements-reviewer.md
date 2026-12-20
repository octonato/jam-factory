NEEDS WORK

## Findings

**1. should-fix: `/jam:take`'s Done step drafts a new PR, and shows its link, on branches that already have an open PR**

Location: `claude-plugin/skills/take/SKILL.md:231` (Done step 2). The codex, gemini and antigravity copies have the same step.

Other skills reuse take's **Done** section, and step 2 never checks the session's flow or whether the branch already has a PR:
- `claude-plugin/skills/feedback/SKILL.md:72` routes into it. `/jam:feedback` only imports from the branch's open PR, so every feedback run in a repo with PRs enabled ends this way.
- `claude-plugin/skills/review/SKILL.md:189` routes a review session run with `--fix` into it. A review session is for a coworker's PR, and **Checks** step 3 refuses to start unless that PR is `OPEN`.
- `review/SKILL.md:77` routes `--fix` on a done build session into it, which can run after the user has opened the PR.

Failing scenario: the user runs `/jam:feedback` on a branch with open PR #12. The run ends by drafting a PR, overwriting `pr.md` and showing a "PR link" to GitHub's new-PR form for that branch. For a review session, it also writes `pr.md` into a coworker's review session and offers to open a PR on their branch. The dashboard hides its button when an open PR exists, but the terminal does not.

Fix: skip step 2 for `flow: review`. Also skip it, or at least drop the new-PR link, when the branch already has an open PR. Either the caller skills say so, or Done checks with `gh pr view --json state`.

**2. should-fix: the reasons for deferring entries are lost when the walk ends on `Fix`**

Location: `claude-plugin/skills/finalize-session/SKILL.md:121` (lines 121-124, "Pick the draft"), with lines 71 and 82. All four plugin copies have the same text.

The decision to redraft rests on an in-conversation flag ("Track whether the walk covered at least one entry"). The reason for deferring an entry is never saved. `Keep` and `Issue` only add `- reviewed: yes` (see the `deferred.md` format in `state.md`). After a `Fix` the skill stops, before it writes the journal and before it drafts anything.

Failing scenario:
1. Finalize #1: the user picks Walk, keeps E1 with a reason, and picks Fix for E2. The skill stops.
2. `/jam:resume` implements the fix. Take's Done redrafts `pr.md` with "the deferred entries left, with their issues", which has no deferral reason.
3. Finalize #2: E1 is reviewed, so the walk has "nothing to cover" and the skill reuses `pr.md`.

The approved PR description never says why E1 was deferred. That breaks the requirement "if the walk covered entries, the description should include why those entries were deferred".

Fix: save the reason in `deferred.md` next to `- reviewed: yes`, for example as a `- reason:` line, and make both drafts include it. Or redraft whenever `deferred.md` holds a reviewed entry.

**3. should-fix: the Open PR button comes back after the branch's PR is merged or closed**

Location: `app/core/dashboard/dashboard.html:4138` (`showOpenPr`) and `:4146` (`loadPrForm`).

The button is hidden only by `worktreePr`, which reads `api/prs`. That list is `gh pr list --state open` (`app/core/src/server/prs.rs:505`). Finalized sessions stay on the bar (`app/core/src/mcp_client.rs:158` passes `include_finalized: true`).

Failing scenario: the user finalizes, pushes, opens the PR with the button, and the PR is squash-merged. The worktree is still there, because the factory never removes it. The finalized session shows **Open PR** again. Clicking it opens a new-PR form prefilled with the old draft, which invites a duplicate PR. This breaks "only when appropriate".

The page already loads the branch's PR in any state into `worktreePrUrl` (from `api/worktrees/pr`, line 2077). Hide the button when that holds a URL for this worktree. No test covers a merged or closed PR.

**4. nit: Open PR uses the worktree's current branch, not the session's branch**

Location: `dashboard.html:4154`.

`prDraftUrl` gets `worktree.branch`, and line 1473 overwrites the session's full `branch` from `session.json` with the folder key. Sessions are listed by worktree path, not by branch. If a linked worktree is switched to a new branch, an older session's button opens `base...{new branch}` with the old draft. Hide the button when the last segment of `worktree.branch` differs from `session.branch`.

**5. nit: Submit closes the tab when the review was posted but its record failed**

Location: `dashboard.html:3798`.

For the 500 reply `Posted {url}, but could not write submitted.md: …`, the review is on GitHub and its URL is known. Still, the tab closes and the URL appears only in the message. The test at `app/core/dashboard/dashboard.test.cjs` ("Submit closes the tab when the post fails…") locks this in. The case is rare (for example, a full disk).

## Questions

- **Percent-encoding by hand.** The terminal link depends on the agent percent-encoding a multi-paragraph Markdown body itself. One unencoded `#` or `&` cuts the body short on GitHub. Should a tool build the link, such as an MCP helper or `jq -rn --arg d … '$d|@uri'`?
- **URL length.** Neither the skills nor `prDraftUrl` cap the URL. The gh CLI refuses to open compare URLs of 8192 characters or more. A long draft with many deferred reasons could pass that. Should the skill or the page warn?
- **Button before push.** The button shows from the end of `/jam:take`, before the user pushes, and then opens a compare page for a branch GitHub does not have. Should the button stay hidden or warn until the branch has an upstream?
- **Blank tab during the post.** Submit opens a blank tab before the POST, and the post includes `gh` calls and a watch scan. The user looks at a blank tab for that whole time. Is that an acceptable price for getting past popup blockers?

## Set aside

- Sessions run in the main checkout get no Open PR button. `findWorktree` lists only linked worktrees, and the worktree card and PR lookups have the same limit (rule 3).
- Finalize shows a new-PR draft even when the branch already has an open PR. The old `.nogit/pr-description.yaml` flow did the same (rule 1).
- `pr.md` is fetched on every render. `loadSubmitted` and `loadOutcomes` also fetch on every render (rule 3).
- `resume`, `feedback` and `review` do not pre-allow `Bash(git log *)` but reach take's Done. Take itself runs `git status`, `git restore`, `git merge-base` and `gh` without pre-allowing them (rule 3).
- The button can flash on a branch with an open PR until the PR list loads. It lasts only until the cached list lands (rule 4).
- `api/prs --limit 100` can miss the branch's PR in very large repos. That limit predates the change (rule 1).
- The shortcut test now drops the `a` key. This fixes a test left stale when 2ea74f3 removed that key, and it is correct.

## Verification

- Reviewed commit `dff72f0` (range `2ea74f3..HEAD`), read in place. The tree was clean and no worktree was created.
- `cargo +1.95.0 test --workspace --offline`: all passed, 1013 tests in total. `skips_the_root_pr_draft` ran rather than skipping, because git is present.
- `cargo +1.95.0 fmt --all -- --check`: clean.
- `cargo +1.95.0 clippy --all-targets --locked -- -D warnings`: clean.
- **Not run:** the dashboard tests in `app/core/dashboard/dashboard.test.cjs`, because this machine has no `node`. I checked the new dashboard tests and their expected URLs by reading them only.
- I compared the four plugin copies of `take`, `state.md` and `finalize-session`. They match apart from tool names and command prefixes.
