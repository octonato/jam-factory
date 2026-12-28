---
disable-model-invocation: true
description: Draft the PR title and description of the current branch. Saves the draft to a file and gives a link that opens GitHub's new-PR form, filled with it. Pass instructions for the draft. Never pushes or opens a PR.
argument-hint: "[instructions for the draft]"
model: sonnet
---

Draft the PR of my current branch.

What I gave you: $ARGUMENTS

It holds my instructions for the draft. It may be empty.

`draft.sh` stands for `${CLAUDE_PLUGIN_ROOT}/scripts/draft.sh`.

## Checks

Stop on the first check that fails.

1. Run `git branch --show-current`. If it prints nothing, HEAD is detached. Tell me to switch to a feature branch and stop.
2. Find the GitHub repo. Run `git remote get-url upstream`, or `git remote get-url origin` when there is no `upstream` remote. `{remote}` is the remote you used. `{github}` is the `owner/repo` in its URL, such as `octonato/jam-factory` in `https://github.com/octonato/jam-factory.git`. If there is no remote, or the URL is not on GitHub, tell me and stop.
3. Find the base, the branch the PR merges into. Take the first that works:
   1. The `parent` in the worktree's `.jam-factory/stack.json`, when the file exists and `git rev-parse --verify --quiet refs/heads/{parent}` finds the branch.
   2. The remote's default branch: `git symbolic-ref --short refs/remotes/{remote}/HEAD`, with the remote prefix dropped.
   3. `main`, when `git rev-parse --verify --quiet main` finds it.

   If none works, ask me for the base. Otherwise tell me the base in one line, and don't ask. When the base branch is not local, use `{remote}/{base}` in the `git log` and `git diff` commands below.
4. If the current branch is the base, tell me to switch to a feature branch and stop.
5. Run `git log {base}..HEAD`. If it prints nothing, tell me the branch has no commit of its own and stop.

## Draft

1. Read the commits from `git log {base}..HEAD` and the changes from `git diff {base}...HEAD`.
2. Draft a title and a description, as my instructions say:
   - The title follows the style of `git log --format=%s -20 {base}`, on one line.
   - The description is short. It holds what the change does, the decisions a reviewer needs, and what was deferred.
3. Run `draft.sh dir`. It prints the path of the drafts folder. If it fails, show me its message and stop.
4. Write the draft to `pr.md` in that folder. When the file exists, read it first, then replace it. The first line is the title, and the description follows a blank line:

   ```markdown
   # {title}

   {description}
   ```

## Session copy

Skip this section when the `jam-factory` tools are missing.

1. Call `list_sessions` with `org`, `repo`, `branch` and `category: session`. The org and the repo are folder names here, not the parts of `{github}`:
   - `branch`: the last segment of the current branch. For `octonato/rate-limit`, it is `rate-limit`.
   - `repo`: the name of the worktree's parent folder.
   - `org`: the name of the folder above the repo folder.
2. When it lists no live session, skip the rest of this section. Otherwise its `session` value is the session id.
3. Read `${CLAUDE_PLUGIN_ROOT}/skills/take/state.md`. It holds the tools and the format of the session's `pr.md`.
4. Save the same title and description to the session's `pr.md`. When `list_files` does not list it, create it with `write_file`. Otherwise read it with `read_file`, and replace it with `write_file` and its version as `expected_version`.

When a call fails, tell me the error in one line and go on to **Link**.

## Link

1. Run `gh pr view --json state,url`. When `state` is `OPEN`, the branch has an open PR. Keep its `url` and skip step 2. When `gh` fails or finds no open PR, go on.
2. Run `draft.sh pr {github} {base} {branch} "{file}"`. It prints the link. If it fails, show me its message and the path of the file, and stop.
   - `{base}`: the base, without the remote prefix.
   - `{branch}`: the full name of the current branch, such as `octonato/rate-limit`.
   - `{file}`: the path of the draft file.
3. Run `git merge-base --is-ancestor HEAD refs/remotes/{remote}/{branch}`, with the full branch name. When it fails, the remote branch is missing or does not hold HEAD. Tell me to push the branch first.
4. When the script printed `body left out`, tell me to paste the body from the file.
5. End with the path of the file and the link, each on its own line. With an open PR, give me its URL in place of the link.

When I ask for changes, edit the file. Then follow **Session copy** and **Link** again, and give me the new link.

## Rules

- You never push, open a PR or submit an issue.
- Write the draft only to the drafts folder and the session's `pr.md`. Never write it at the repo root or in `.nogit/`, and never give it only in chat.
- Build the link only with `draft.sh`. Never encode a link by hand.
