# Plan: PR and issue drafts in `.jam-factory/drafts/`, with a link

**Goal:** every command that drafts a PR or an issue saves the draft to `{worktree}/.jam-factory/drafts/` and gives a link that opens GitHub's form, filled with it.

**Architecture:** a POSIX `sh` script, `draft.sh`, creates the folder and builds the link from the draft file. Each plugin holds an identical copy in `scripts/`. The commands and skills tell the agent to write the file, then to run the script.

**Rules for every task:**

- Never commit.
- The four plugins hold the same text, adapted to each one. Claude uses `${CLAUDE_PLUGIN_ROOT}`. Codex and Antigravity say "the plugin root", and Gemini "the extension root". Codex commands are `$jam:{name}`. Match the wording that each file already uses.
- Write short sentences and plain words. A comment states what the thing is, in one sentence.

### Task 1: The `draft.sh` script and its tests

Files:

- Create `claude-plugin/scripts/draft.sh`, executable.
- Create identical, executable copies in `codex-plugin/scripts/`, `gemini-plugin/scripts/` and `antigravity-plugin/scripts/`.
- Create `app/tui/tests/draft_script.rs`, next to `stack_script.rs` and in its style.

The draft file:

```markdown
# {title}

{body}
```

The first line is `# {title}`. The body is everything after it, without the leading blank lines and the trailing newlines.

The script uses only `sh`, `git` and standard tools such as `sed`, `od`, `tr` and `awk`. It must work on macOS and Linux. It sets `LC_ALL=C`, as `stack.sh` does. Its header comment gives the usage.

- `draft.sh dir`: finds the root with `git rev-parse --show-toplevel`. Creates `{root}/.jam-factory/drafts`. Writes `*` to `{root}/.jam-factory/.gitignore` when the file is missing, and leaves an existing one unchanged. Prints the absolute path of the drafts folder.
- `draft.sh pr <owner/repo> <base> <branch> <file>`: prints `https://github.com/{owner/repo}/compare/{base}...{branch}?expand=1&title={title}&body={body}`.
- `draft.sh issue <owner/repo> <file>`: prints `https://github.com/{owner/repo}/issues/new?title={title}&body={body}`.

Encode the base, the branch, the title and the body byte by byte. Keep letters, digits, `-`, `.`, `_` and `~`. Encode every other byte as `%XX`, in uppercase. Print `owner/repo` as it is, and fail when it is not `owner/name` made of letters, digits, `-`, `.` and `_`.

Leave out `&body=` when the body is empty. When the link is over 8000 bytes, print the link without `&body=...`, print `body left out: the link is too long` on stderr, and exit with `0`.

Fail with a message on stderr, exit code `1` and an empty stdout when: the file is missing, its first line is not `# ` and a non-empty title, the arguments are wrong, or `dir` runs outside a git repository.

Tests:

- `dir` creates the folder and the `.gitignore`, from the root and from a subfolder of a linked worktree with a space in its path. `git status --porcelain` stays empty.
- `dir` leaves an existing `.gitignore` unchanged.
- `pr` and `issue` print the exact expected link for a small draft, with a `/` in the branch.
- A title and a body with `&`, `#`, `%`, `+`, `?`, `=`, quotes, backticks, `$`, `\`, newlines, tabs, accents and an emoji decode back to the original. Use `percent_encoding::percent_decode_str`.
- A link of exactly 8000 bytes keeps its body. One more byte drops the body, prints the stderr line and exits with `0`.
- Each failure case above.
- The four copies hold the same bytes, and each one is executable.

Check: `cargo test -p jam-board --test draft_script` in `app/`, then the formatter check and clippy as `app/justfile` runs them.

### Task 2: `gh-pr-create` and `gh-issue-create` in the four plugins

Files:

- Create `claude-plugin/commands/gh-pr-create.md`, `codex-plugin/skills/gh-pr-create/SKILL.md`, `codex-plugin/skills/gh-pr-create/agents/openai.yaml`, `gemini-plugin/commands/gh-pr-create.toml` and `antigravity-plugin/skills/gh-pr-create/SKILL.md`.
- Change the `gh-issue-create` file of each plugin.
- Look at how each plugin lists its commands and skills. Add `gh-pr-create` wherever `gh-issue-create` is listed.

Manual start only:

- Claude and Antigravity: set `disable-model-invocation: true` in the frontmatter of both.
- Codex: set `allow_implicit_invocation: false` in the `openai.yaml` of both.
- Gemini: keep both as commands. Add no skill.

Rules that both files state:

- Find `owner/repo` from `git remote get-url upstream`, or from `origin` when there is no `upstream`. Stop when the URL is not on GitHub.
- Run `draft.sh dir` and write the draft in the folder it prints, in the format of Task 1. Write it nowhere else: not at the repo root, not in `.nogit/`, and never only in chat.
- Build the link only with `draft.sh`. Never encode a link by hand.
- End with the path of the file and the link, each on its own line. When the script prints `body left out`, tell me to paste the body from the file.
- When I ask for changes, edit the file, run the script again and give the new link.
- Never submit an issue, open a PR or push.

`gh-pr-create`, with my free text as instructions for the draft:

1. Stop when HEAD is detached.
2. Find the base with the same list as **New session** step 1 of the `take` skill: the `parent` in `.jam-factory/stack.json`, the remote's default branch, then `main`. Ask me when none works. Stop when the current branch is the base. Use `{remote}/{base}` in git commands when the base is not local.
3. Read `git log {base}..HEAD` and `git diff {base}...HEAD`. Stop when the branch has no commit of its own.
4. Draft the title and the description. The title follows the style of `git log --format=%s -20 {base}`, on one line. The description is short: what the change does, the decisions a reviewer needs, and what was deferred.
5. Write the draft to `pr.md` in the drafts folder. Replace the draft that is there. Read it first when it exists.
6. When the `jam-factory` tools are available, call `list_sessions` with the org, the repo, the branch and `category: session`. When it lists a live session, save the same title and description to the session's `pr.md`, in the format of `skills/take/state.md`. When the write fails, tell me the error in one line and go on.
7. Run `gh pr view --json state,url`. When it reports an open PR, give me the file and that URL, and skip the new-PR link. Otherwise run `draft.sh pr` with the full branch name.
8. Tell me to push the branch first when the remote branch is missing or does not hold HEAD.

`gh-issue-create` changes:

- The remote rule above replaces the `upstream`-only rule.
- Keep steps 1, 3 and 4 on reading the code and on the content of the title and the body. Drop the line that asks for feedback before creating.
- Write the draft to `issue-{short-title}.md` in the drafts folder. `{short-title}` is the title in kebab-case, at most five words. When the name is taken by another issue, add a numeric suffix. Never overwrite another issue's draft.
- Drop the `--web` rule. Keep the rule to never create an issue in a repo that does not match the remote.
- Update the description in the frontmatter: it saves a draft and gives a link.

Check: read each file as the agent that would run it. Compare the four versions: they differ only in paths, command names and format. The `.toml` files parse.

### Task 3: `take` and `finalize-session` use the drafts folder

Files, in each of the four plugins:

- `skills/take/SKILL.md`: **Done** and **PR draft**.
- `skills/take/state.md`: the **pr.md** section.
- `skills/finalize-session/SKILL.md`: **Record a decision**, **PR description** and **Rules**.

Changes:

- `take`, **Done**: after it saves the session's `pr.md`, write the same title and description to `pr.md` in the folder that `draft.sh dir` prints, in the format of Task 1. Do this even when the session write fails. Build the link with `draft.sh pr`. Show the PR title, the description, the path of the file and the link.
- `take`, **PR draft**: keep the rules on the title, the description and the values of `{github}`, `{base}` and `{branch}`. Replace the percent-encoding rule with the `draft.sh pr` call. When the script prints `body left out`, tell me to paste the body from the file.
- `finalize-session`, **PR description**:
  - When it reuses the session's `pr.md` and the worktree's `drafts/pr.md` holds another title or description, I edited the file by hand. Use the file's version, and tell me so in one line.
  - Before it shows the draft, write it to `drafts/pr.md` and build the link with `draft.sh pr`. After each change I ask for, update the file and the link.
  - Without a live session, still write the file. Skip only the session's `pr.md`.
  - Show and end with the path of the file and the link.
- `finalize-session`, **Rules**: the rule to show the draft before saving applies to the session's `pr.md`.
- `finalize-session`, **`Issue`** in the deferred walk: follow the plugin's `gh-issue-create` file with the entry as input. Give me the file and the link. Drop `gh issue create --web`. Keep the rest: ask for the issue's URL, then set `issue`, `reviewed` and `reason`.
- `state.md`, **pr.md**: say in one line that the worktree's `.jam-factory/drafts/pr.md` holds the same draft for me, and that the Jam Board page reads only the session's `pr.md`.
- Where a plugin's file has an `allowed-tools` line, add `Bash(*/scripts/draft.sh *)` to `take`, `resume` and `finalize-session`. `resume` runs the **Done** section of `take`.

Check: search the four plugins for `--web`, `Percent-encode` and `%2F`. No instruction to encode by hand or to run `gh issue create --web` is left.

### Task 4: README and glossary

Files: `README.md` and `GLOSSARY.md`.

- **Commands** table: add `/jam:gh-pr-create`. Update `/jam:gh-issue-create`: it saves a draft and gives a link. Say that you start both by hand.
- **Local storage**: add `.jam-factory/drafts/` with `pr.md` and `issue-{short-title}.md`. Name the commands and skills that write there. Update the sentence that lists who uses the folder.
- The `done` stage and the `/jam:finalize-session` texts: the draft is also in `.jam-factory/drafts/pr.md`, and the link comes with it. Say that a link that is too long carries only the title.
- `GLOSSARY.md`: update **PR draft** to name both files. Add **Issue draft** after it. Follow the rules in `AGENTS.md`: one to three short sentences that state what the term is.

Check: every path and command name in the new text exists in the repo after tasks 1 to 3.
