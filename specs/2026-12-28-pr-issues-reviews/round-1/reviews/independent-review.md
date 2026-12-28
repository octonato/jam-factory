**Verdict: NEEDS WORK**

`draft.sh` is solid, and the four plugins say the same thing. One rule in `/jam:finalize-session` can put the wrong text in a PR.

## Findings

### 1. should-fix: `/jam:finalize-session` takes any other text in the draft file for a hand edit

**Location:** `claude-plugin/skills/finalize-session/SKILL.md:126`. The same rule is in `codex-plugin/skills/finalize-session/SKILL.md:122`, `gemini-plugin/skills/finalize-session/SKILL.md:121` and `antigravity-plugin/skills/finalize-session/SKILL.md:122`.

**Rationale:** When the draft file differs from the session's `pr.md`, the skill says "I edited it by hand. Use the file's version". The session's `pr.md` belongs to one branch. The draft file belongs to the worktree, and nothing in it names its branch. A difference does not show which file is newer, or that the file is for this branch.

**Scenario A, another branch's draft.** README.md:484 supports sessions on feature branches in the main checkout.

1. On `me/a`, `/jam:take` reaches **Done**. It writes A's draft to the session's `pr.md` and to `.jam-factory/drafts/pr.md`.
2. Switch to `me/b` in the same checkout. `/jam:take` or `/jam:gh-pr-create` replaces `.jam-factory/drafts/pr.md` with B's draft.
3. Switch back to `me/a` and run `/jam:finalize-session`, with no deferred entry to walk.
4. The skill sees a difference, says you edited the file by hand, and picks B's draft for A. Once approved, step 6 also saves B's text over A's `pr.md`. The Open PR button then fills A's form with it.

I ran the script part of this in a scratch repo. `draft.sh dir` printed the same folder on both branches. The link for `me/a` came out as `.../compare/main...me%2Fa?expand=1&title=feat%3A%20B&body=B%20body`.

**Scenario B, a regression.** You edit the session's `pr.md` after `/jam:take`. Before this change, the skill reused that text. Now the older draft file wins, and your edit is dropped with a message that says the opposite.

The approval step shows the draft, so you can catch both cases. The one-line message points you the wrong way.

### 2. nit: `/jam:review --fix` reaches the draft step without permission to run `draft.sh`

**Location:** `claude-plugin/skills/review/SKILL.md:6`, `codex-plugin/skills/review/SKILL.md:4`

`/jam:review --fix` follows the **Done** section of `take/SKILL.md`, and README.md:849 lists it as a command that saves the draft. The change adds `Bash(*/scripts/draft.sh *)` to `take`, `resume` and `finalize-session`, but not to `review`. So `/jam:review --fix -a` can stop on a permission prompt at the end of the run. It is a nit because `gh pr view`, in the same section, is not in that list either.

### 3. nit: a script failure inside the deferred walk says "stop"

**Location:** `claude-plugin/skills/finalize-session/SKILL.md:93`, `claude-plugin/commands/gh-issue-create.md:42` and `gh-issue-create.md:54`, and their copies in the other plugins

The `Issue` choice now follows `gh-issue-create.md` as a whole. That file says "show its message and stop" when `draft.sh` fails. Read literally, this ends the walk before the entry is marked and before the session is finalized. The **PR description** section handles the same failure with "tell me its message in one line and go on".

## Questions

- **Forks.** With an `upstream` remote, `/jam:gh-pr-create` builds `{upstream}/compare/{base}...{branch}` and looks for the pushed branch only in `refs/remotes/upstream/`. If the branch is pushed to a fork at `origin`, I expect the link to find no such branch, and the command asks for a push that already happened. `/jam:take`, `/jam:finalize-session` and the Open PR button build the link the same way, so this is not a finding. Are forks out of scope?
- **After finalize.** `/jam:gh-pr-create` updates the `pr.md` of a live session only. `list_sessions` leaves out finalized sessions by default. If you redraft after `/jam:finalize-session`, the draft file and the link hold the new text, and the Open PR button still opens the old one. Is that intended?
- **Hand edits outside the reuse case.** `/jam:finalize-session` redrafts over the draft file when the branch has no live session, or after a deferred walk. A draft you just steered with `/jam:gh-pr-create` or edited by hand is replaced. The README says "A new draft replaces it". Is that what you want here too?

## Assessment

- **Correctness:** The change fixes the cause of the broken links. A script encodes every byte, and no skill encodes by hand any more. The drafts live in `drafts/`, so they do not touch Jam Board's own `pr.md` and `issue.md`.
- **Open PR button:** The dashboard code is unchanged, and the format of the session's `pr.md` is unchanged.
- **Start by hand only:** Both commands have `disable-model-invocation: true` in Claude and Antigravity, and `allow_implicit_invocation: false` in Codex. In Gemini they are commands.
- **Git ignores the drafts:** `draft.sh dir` writes `.jam-factory/.gitignore` with `*` when it is missing, and keeps an existing one, as `notes.rs` does.
- **Test integrity:** The only change under `app/` is the new test file. No existing test changed.
- **Scope:** Every changed file belongs to the task.
- **Project rules:** `AGENTS.md` asks for glossary entries. The change updates **PR draft** and adds **Issue draft**.

## Verification

- **Target:** `40624684d100fd394608a17977dd1d2f75bef6ba..3b1f610029d249582fb566a6f1f06a610251cdae`, 4 commits.
- **Tests:** I ran `cargo +1.95.0 test --locked --test draft_script` on Linux in a throwaway worktree at HEAD: 13 passed.
- **Mutation:** I dropped `-v` from `od`, which collapses repeated bytes. `a_link_over_8000_bytes_leaves_the_body_out` failed, so the tests catch it. The copy check failed too, as expected.
- **Portability:** I compared one draft with accents, an emoji, quotes, `%41`, a tab and a CR against Python's `quote()`. All nine pairs of `dash`, `bash` and `busybox sh` with `gawk`, `mawk` and `busybox awk` matched.
- **Gemini:** Both changed `.toml` commands parse.
- **Not run:** the rest of the Rust tests, the dashboard tests, macOS `sh`, `sed` and `awk`, the skills in a live agent, and the links on GitHub.
- The throwaway worktree is removed, and the checkout is clean.
