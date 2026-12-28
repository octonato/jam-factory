**NEEDS WORK**: four `should-fix` findings and two `nit` findings. `draft.sh` and its link encoding are sound. The problems are in the skill texts that decide which draft to use and where to save it.

I read the skill texts and ran the script tests. I did not run the skills themselves, so the scenarios below follow from the instructions as written.

## Findings

### 1. `should-fix`: `/jam:finalize-session` can use another branch's draft for this PR

Location: `claude-plugin/skills/finalize-session/SKILL.md:126`. Same text at `codex-plugin/skills/finalize-session/SKILL.md:122`, `gemini-plugin/skills/finalize-session/SKILL.md:121` and `antigravity-plugin/skills/finalize-session/SKILL.md:122`.

The step says that when the draft file differs from the session's `pr.md`, "I edited it by hand. Use the file's version". A difference does not prove a hand edit. The draft file is one fixed path per worktree, and nothing in it names its branch.

Failing scenario, in a main checkout, which `claude-plugin/skills/take/SKILL.md:4` supports:
1. `/jam:take` finishes on branch A. The session's `pr.md` and `drafts/pr.md` hold draft A.
2. The user switches to branch B in the same checkout. `/jam:take` or `/jam:gh-pr-create` replaces `drafts/pr.md` with draft B.
3. The user switches back to A and runs `/jam:finalize-session` with no deferred entry.
4. The skill finds a difference and picks draft B for A's PR. It says the user edited it.
5. If the user approves, step 6 writes draft B over A's session `pr.md`. The Open PR button then shows it too.

The same rule reverses a change made only to the session's `pr.md`, for example by an agent with `edit_file`. The older draft file wins. Before this change, the skill reused the session's `pr.md` as it was.

Fix: when the two differ, show both and ask which one to use. Or record the branch with the draft, and ignore a draft of another branch.

### 2. `should-fix`: `/jam:finalize-session` drops hand edits without a word when it redrafts

Location: `claude-plugin/skills/finalize-session/SKILL.md:125` and `:132`, and the same steps in the other three plugins.

The skill keeps hand edits only on the "reuse" path. On the "redraft" path it drafts from the session files, and step 3 replaces the draft file before I approve anything in step 5.

Failing scenario:
1. `/jam:take` writes `drafts/pr.md`.
2. The user rewrites the description in that file.
3. The user runs `/jam:finalize-session`, picks `Walk`, and keeps one deferred entry.
4. The first bullet of step 1 applies, so the skill redrafts and overwrites the file. It never mentions the edits. Git ignores the file, so git cannot restore it.

Any session with a `- reason:` line in `deferred.md` takes this path on every run.

Fix: when the draft file differs from the session's `pr.md`, start the redraft from the file's text, or ask first.

### 3. `should-fix`: `/jam:gh-pr-create` gives a dead link when the branch lives on a fork

Location: `claude-plugin/commands/gh-pr-create.md:21`, `:63` and `:67`. Same steps in `codex-plugin/skills/gh-pr-create/SKILL.md:19`, `:61`, `:65`; `gemini-plugin/commands/gh-pr-create.toml:17`, `:59`, `:63`; `antigravity-plugin/skills/gh-pr-create/SKILL.md:20`, `:62`, `:66`.

The command prefers the `upstream` remote and uses it for both the base and the head branch. In the usual fork setup, `upstream` is the base repo and `origin` is the user's fork.

Failing scenario: the user pushed `me/fix` to `origin`.
- The link is `github.com/{upstream repo}/compare/main...me%2Ffix`. That branch does not exist in the upstream repo.
- The push check looks for `refs/remotes/upstream/me/fix`. It fails, so the command says "push the branch first" even though the user already pushed.

Evidence: `https://github.com/cli/cli/compare/trunk...no-such-branch-here?expand=1&title=t` returns HTTP 404. With an owner prefix, `trunk...cli%3Atrunk` returns 200.

On finding rule 3: the link in `/jam:take` and in `app/core/dashboard/dashboard.html:1965` also has no owner prefix. I kept the finding because the remote choice and the push check are new here, and no sibling checks the head branch against `upstream`. `claude-plugin/skills/take/feedback.md:26` does handle a head repo on a fork.

Fix: find the remote the branch is pushed to. Use it for the push check. When its owner differs from the base repo's owner, pass `{owner}:{branch}` to `draft.sh`, which already encodes the colon.

### 4. `should-fix`: after `/jam:finalize-session`, `/jam:gh-pr-create` leaves the Open PR button on the old draft

Location: `claude-plugin/commands/gh-pr-create.md:50` and `:54`; `codex-plugin/skills/gh-pr-create/SKILL.md:48`, `:52`; `gemini-plugin/commands/gh-pr-create.toml:46`, `:50`; `antigravity-plugin/skills/gh-pr-create/SKILL.md:49`, `:53`.

The command calls `list_sessions` without `include_finalized`, so it does not see a finalized session and skips the session copy. It does not say that it skipped it.

Failing scenario:
1. `/jam:finalize-session` saves the approved draft A and finalizes the session.
2. Before opening the PR, the user runs `/jam:gh-pr-create mention the migration`.
3. The draft file and the terminal link hold draft B. The session's `pr.md` still holds draft A.
4. The button still shows, because `showOpenPr` in `dashboard.html:4138` does not check `finalized`. It opens GitHub's form with draft A.

This also breaks the new line at `claude-plugin/skills/take/state.md:237`, which says both files hold the same draft. `claude-plugin/skills/finalize-session/SKILL.md:148` confirms that the tools accept a write to a finalized session.

Fix: when no live session exists, take the branch's newest finalized one with `include_finalized: true`. Or tell the user that the button keeps the old draft.

### 5. `nit`: `/jam:review --fix` was left out of the `draft.sh` permission

Location: `claude-plugin/skills/review/SKILL.md:6` and `codex-plugin/skills/review/SKILL.md:4`.

`README.md:849` says `/jam:review --fix` also saves the draft. It does so through the **Done** section of `take/SKILL.md`. The change added `Bash(*/scripts/draft.sh *)` to `take`, `resume` and `finalize-session`, but not to `review`. So `/jam:review --fix -a` can stop at a permission prompt before its final summary.

### 6. `nit`: `state.md` does not name the new writer of `pr.md`

Location: `claude-plugin/skills/take/state.md:235` and `:94`, and the copies in the other three plugins.

Line 235 lists only `/jam:take` and `/jam:finalize-session` as writers of the session's `pr.md`. Line 94 says a vibe session gets `pr.md` only from `/jam:finalize-session`. `/jam:gh-pr-create` now writes it in both cases.

## Questions

none

## Set aside

- `/jam:just-vibe` drafts no PR when it finishes: it did not before, and the README does not claim it.
- An existing `.jam-factory/.gitignore` without `*` is left as it is: `app/core/src/server/notes.rs` and `stack.sh` do the same.
- The Open PR button has no 8000-byte limit: that code predates the change.
- A stale local base branch in `git log {base}..HEAD`: `take` and `finalize-session` use the same convention.
- A title so long that the title-only link passes 8000 bytes: not realistic for a one-line title.
- `{branch}` is not quoted in the `draft.sh pr` call, so a name with `&` or `(` needs quoting by the agent: rare in branch names.

## Verification

- Reviewed `40624684..3b1f610` (HEAD). The worktree is clean after the review.
- `cargo test --locked -p jam-board --test draft_script`: 13 passed, 0 failed.
- `cargo clippy --locked -p jam-board --test draft_script -- -D warnings` and `cargo fmt --all -- --check`: clean.
- The four `draft.sh` copies have the same MD5. Both Gemini command files parse as TOML.
- Compared `gh-pr-create` in Claude with the Gemini and Antigravity versions: only the frontmatter, argument and path wording differ. I read the Codex version in the diff.
- Manual start is set for both commands in Claude and Antigravity (`disable-model-invocation: true`) and in Codex (`allow_implicit_invocation: false`). In Gemini they exist only as commands.
- Not run: the Jam Board page tests, because `node` is not installed here. The diff does not touch `app/core`.
- Not run: `draft.sh` with the macOS `sed`, `awk` and `od`. I tested on Linux only.
