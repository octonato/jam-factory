# Spec: PR and issue drafts in `.jam-factory/drafts/`, with a link

## Goal

When Renato runs a command that drafts a PR description or an issue, the agent always does two things:

1. It saves the draft to a file in `{worktree}/.jam-factory/drafts/`.
2. It ends with a link that opens GitHub's form, filled with the draft.

Today the draft lands in the chat, at the repo root, in `.jam-factory/` or in `.nogit/`. No command drafts a PR description on its own, and `/jam:gh-issue-create` names no file. The agent also percent-encodes the links by hand, so some links break. The file is the fallback when a link breaks.

## Goals

- One place for every PR and issue draft, in every repo.
- The commands add nothing to the context until I run them.
- A script encodes the link. The agent never does.
- `/jam:take`, `/jam:finalize-session` and `/jam:gh-issue-create` follow the same rule.
- The change covers the Claude, Codex, Gemini and Antigravity plugins.

## Non-goals

- Plain requests, such as "write me a PR description". The rule applies only when I run a command.
- Reviews. GitHub has no URL that prefills a review or a comment. `/jam:review` keeps writing `round-N/submit.md`, and Submit on Jam Board posts it.
- The Jam Board page and the **Open PR** button. They keep reading the session's `pr.md`.
- The `jam-factory` server and its tools.
- The issue links in the journal.
- Pushing a branch, opening a PR or submitting an issue.

## Constraints

- Jam Board already writes `.jam-factory/pr.md` and `.jam-factory/issue.md` in a worktree. They hold the title and the link of its PR or issue. The drafts must not overwrite them, so they go in `drafts/`.
- Git must ignore the folder. `.jam-factory/.gitignore` holds `*`, and whoever creates the folder writes it.
- GitHub rejects very long URLs. The journal caps its links at 8000 bytes.
- The factory never pushes, opens a PR or submits an issue.

## Approaches

1. **Commands plus a script (picked).** A new `gh-pr-create` sits next to `gh-issue-create`. Only I start them. A script builds the link from the draft file. It works in any repo with a GitHub remote and needs no server change. The cost is one copy of the script per plugin, as with `fetch-comments.sh`.
2. **Commands plus a `jam-factory` tool.** One implementation in Rust. The tools accept only the repos in `~/.jam-factory/config.json`, so other repos would need an exception.
3. **A rule that a hook adds to every conversation.** The agent always sees it. It costs context in every session and still needs a script or a tool for the link.

## Design

### Draft files

| Draft | File |
|---|---|
| PR | `.jam-factory/drafts/pr.md` |
| Issue | `.jam-factory/drafts/issue-{short-title}.md` |

`{short-title}` is the issue title in kebab-case, a few words long. The format of both:

```markdown
# {title}

{body}
```

The first line is the title. The body is everything after it and one blank line. A worktree holds one PR draft, and a new draft replaces it. A new issue whose file name is taken gets a numeric suffix. A change to an existing draft edits its file.

### Script: `draft.sh`

A POSIX `sh` script with no dependency beyond the standard tools and `git`. Each plugin holds an identical copy.

- `draft.sh dir`: creates `.jam-factory/drafts/` at the root of the current worktree, and `.jam-factory/.gitignore` with `*` when it is missing. Prints the absolute path of the drafts folder.
- `draft.sh pr <owner/repo> <base> <branch> <file>`: prints `https://github.com/{owner/repo}/compare/{base}...{branch}?expand=1&title={title}&body={body}`.
- `draft.sh issue <owner/repo> <file>`: prints `https://github.com/{owner/repo}/issues/new?title={title}&body={body}`.

The script percent-encodes the base, the branch, the title and the body byte by byte. It keeps only letters, digits, `-`, `.`, `_` and `~`.

When the link is over 8000 bytes, the script prints the link without `body`. It also prints `body left out: the link is too long` on stderr and still exits with `0`. It fails with a message on stderr when the file is missing or its first line is not `# {title}`.

### `gh-pr-create` (new)

I run it by hand. Free text after the command steers the draft. Its steps:

1. Find `owner/repo` from the remote: `upstream` when it exists, otherwise `origin`. Stop when the remote is not on GitHub.
2. Find the base as `/jam:take` does: the parent in `stack.json`, the remote's default branch, then `main`. Stop when the current branch is the base or HEAD is detached.
3. Draft the title and the description from the commits and the diff against the base, plus what I asked for. The title follows the repo's commit style. The description is short.
4. Run `draft.sh dir` and write `pr.md` there.
5. When the branch has a live build or vibe session, also save the draft to the session's `pr.md`, in the format of `state.md`. Skip this without the `jam-factory` tools.
6. Run `draft.sh pr` and end with the file path and the link. Tell me to push the branch first when the remote does not have it, or lacks its last commits. When the body was left out, tell me to paste it from the file.

When the branch already has an open PR, the agent still writes the file. It gives the PR's URL instead of the new-PR link.

### `gh-issue-create` (changed)

- It uses the same remote rule as `gh-pr-create`.
- It writes the draft file before it shows anything. It then gives the file path and the link. It no longer asks for feedback first: I can ask for changes after.
- It drops the `--web` rule, which contradicts the link. It still never submits an issue.

### `take` and `finalize-session` (changed)

- **`take`, Done**: it saves the PR draft to the session's `pr.md`, as today, and to `.jam-factory/drafts/pr.md`. It builds the link with `draft.sh pr` and shows the file path with the link.
- **`finalize-session`, PR description**: the same, before it shows the draft. After each change I ask for, it updates the file and the link. Without a live session, it still writes the file.
- **`finalize-session`, `Issue` in the deferred walk**: it follows `gh-issue-create` and gives me the file and the link. It no longer runs `gh issue create --web`.
- The PR link rules that say to percent-encode by hand go away.

### Manual start only

The agent never starts `gh-pr-create` or `gh-issue-create`, and neither one adds its description to the context:

- Claude and Antigravity: both set `disable-model-invocation: true`. `gh-issue-create` does not set it today.
- Codex: both set `allow_implicit_invocation: false`.
- Gemini: both stay commands, in `commands/*.toml`.

`finalize-session` still follows `gh-issue-create` by reading its file.

Both commands also say never to write a draft anywhere else, such as the repo root or `.nogit/`, and never to give it only in chat.

### Documentation

- `README.md`: add `/jam:gh-pr-create`, update `/jam:gh-issue-create`, and add `.jam-factory/drafts/` to **Local storage**. Update the text on the PR draft in the `done` stage and in `/jam:finalize-session`.
- `GLOSSARY.md`: update **PR draft** to name both files. Add **Issue draft**.

## How to check it

- Rust tests run the script, as `app/tui/tests/stack_script.rs` does for `stack.sh`. They cover `&`, `#`, `%`, `+`, quotes, backticks, newlines, emoji and a branch with `/`. They also cover the 8000-byte limit, a missing file, a file with no title, and `dir` with and without a `.gitignore`.
- A test checks that the four copies of the script are identical.
- By hand, after `just install`: run `/jam:gh-pr-create` and `/jam:gh-issue-create` in a worktree. The files exist, and the links open the filled forms.

## Decisions

- **The worktree always holds the draft.** Renato wants one place to look. The session's `pr.md` stays as a second copy, because the **Open PR** button reads it.
- **Reviews stay as they are.** No GitHub link can carry one, and Renato is fine with the Jam Board button.
- **Commands plus a script.** It works in every repo and needs no server change.
- **Manual start only.** Renato prefers that the commands stay out of the context. Plain requests keep no fixed place for the draft.

## Assumptions

- The drafts go in a `drafts/` subfolder, because Jam Board uses the names `pr.md` and `issue.md` in `.jam-factory/`.
- A link that is too long drops the whole body. A cut body is easy to post by mistake.
- The commands keep the `gh-` prefix: `gh-pr-create` matches `gh-issue-create`.
- `gh-issue-create` no longer waits for feedback before it gives the link. The issue is never submitted without a click on GitHub.
- Both commands fall back to `origin` when there is no `upstream` remote. Today `gh-issue-create` works only with `upstream`.
