# /jam:finalize-session Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Add `/jam:finalize-session`, the `prEnabled` repo setting, and the MCP tools `repo_config` and `commit_session`.

**Architecture:** `prEnabled` joins `RepoEntry` in the store crate. The commit-and-archive code moves from `app/core/src/server/commit.rs` into the store crate behind two small traits, so Jam Board and the MCP server run the same code. The new skill is Markdown in the four plugin folders and calls the two new tools.

**Tech Stack:** Rust 2024 workspace in `app/` (crates `store`, `mcp`, `core`), rmcp tools, Markdown skills.

**Spec:** `spec.md` of this session. Read it before each task.

## Global Constraints

- Gates: run `just build` in `app/` (fmt check, clippy `-D warnings`, dashboard and Rust tests). It must pass after each Rust task.
- Every new Rust file starts with the Apache license header of the other files.
- Comments and docs follow the comment and plain-English rules in `~/.claude/CLAUDE.md`: one sentence per doc comment, what the thing is or does.
- The config key is `prEnabled`. A missing field means `true`.
- The PR description file is `.nogit/pr-description.yaml`, with the keys `title` and `description`.
- The skill never pushes, never deletes a branch or worktree, and merges only after I confirm.
- Jam Board's **Commit and archive** keeps its behaviour, its HTTP codes and its tests.

## Review Focus

- The main checkout has another branch checked out, or uncommitted changes: the skill asks and never merges. (Task 3 skill text.)
- `git merge --squash` conflicts: the skill runs `git reset --merge`, so the main checkout ends clean. (Task 3 skill text.)
- A second run after `Fix` decisions: the walk covers only entries without `- reviewed: yes`, and asks nothing when none is left. (Task 3 skill text.)
- `commit_session` on a session whose worktree is not a configured checkout fails with `forbidden`, before any git call. (Task 2 test.)
- `prEnabled` of the wrong type is a config error, not `true`. (Task 1 test.)

---

### Task 1: `prEnabled` and the `repo_config` tool

**Files:**
- Modify: `app/store/src/root.rs` (`RepoEntry`, `RepoConfig`, `repo_entry`, tests)
- Modify: every other constructor of `RepoEntry` the compiler names, such as tests in `app/core/src/server/repos.rs`
- Modify: `app/mcp/src/tools.rs` (new args struct and tool)
- Modify: `app/mcp/src/excerpt.rs` (`ExcerptError::Config`)
- Modify: `app/mcp/tests/stdio.rs` (`TOOLS` list)
- Modify: `README.md` (`repos` fields list near line 186)

**Interfaces:**
- Produces: `RepoEntry.pr_enabled: bool`.
- Produces: MCP tool `repo_config` with args `org: String`, `repo: String`. Reply: `{"location": "<abs path>", "github": "<owner/name>", "specDir": "<dir>" | null, "prEnabled": true | false}`.
- Produces: `ExcerptError::Config(String)` with code `bad_config`.

- [ ] **Step 1: Write the failing store tests** in `root.rs`:
  - `pr_enabled_defaults_to_true`: `{ "repos": { "x/r": { "location": "~/c/x/r/main" } } }` gives `pr_enabled == true`.
  - `pr_enabled_reads_false`: `"prEnabled": false` gives `pr_enabled == false`.
  - `pr_enabled_of_another_type_is_an_error`: `"prEnabled": "no"` makes `resolve_repo_entries` fail.
  - Extend the existing full-entry test (around line 778) with `"prEnabled": false`.
- [ ] **Step 2: Run** `cargo test -p jam-factory-store pr_enabled` in `app/`. Expected: FAIL to compile on `pr_enabled`.
- [ ] **Step 3: Implement.** Add `#[serde(rename = "prEnabled")] pr_enabled: Option<bool>` to `RepoConfig` and `pub pr_enabled: bool` to `RepoEntry`, set with `unwrap_or(true)`.
- [ ] **Step 4: Run** `cargo test -p jam-factory-store`. Expected: PASS.
- [ ] **Step 5: Write the failing MCP tests** in `tools.rs` tests, using the `home(keys)` helper of `access::tests`:
  - `repo_config_gives_the_entry_with_defaults`: for a configured key, the reply holds the `location` of `checkout(home, key)`, `github` equal to the key, `specDir: null` and `prEnabled: true`.
  - `repo_config_of_a_missing_repo_is_not_found`: code `not_found`.
  - `repo_config_with_a_bad_config_is_bad_config`: a config with `"prEnabled": 3` gives code `bad_config`.
- [ ] **Step 6: Implement** `async fn repo_config(&self, Parameters(args): Parameters<RepoArgs>) -> CallToolResult`. It calls `root::resolve_repo_entries(&home)`, maps a `ReposError` to `ExcerptError::Config(error.to_string())`, and finds the entry whose `key` is `{org}/{repo}`, else `StoreError::NotFound("{org}/{repo} has no repos entry")`. Tool description: "Returns the `repos` entry of `org/repo` in `~/.jam-factory/config.json`: `location`, `github`, `specDir` and `prEnabled`, with their defaults. Fails with `not_found` when it has no entry."
- [ ] **Step 7: Add** `"repo_config"` to `TOOLS` in `app/mcp/tests/stdio.rs` (sorted, length 14).
- [ ] **Step 8: Document** `prEnabled` in the README `repos` fields list: "`prEnabled`: `true` when you open a PR for the repo's branches, `false` when you merge them into the base yourself. `true` by default. `/jam:finalize-session` reads it." Add `"prEnabled": false` to the config line near line 568.
- [ ] **Step 9: Run** `just build` in `app/`. Expected: PASS.

### Task 2: Shared commit-and-archive and the `commit_session` tool

**Files:**
- Create: `app/store/src/commit.rs` (moved from `app/core/src/server/commit.rs`, with its tests)
- Modify: `app/store/src/lib.rs` (`pub mod commit;`)
- Delete: `app/core/src/server/commit.rs`; modify `app/core/src/server/mod.rs` and `app/core/src/server/api.rs` to use the store module
- Modify: `app/mcp/src/tools.rs`, `app/mcp/src/excerpt.rs`, `app/mcp/tests/stdio.rs`
- Modify: `README.md` (**Commit and archive** section)

**Interfaces:**
- Consumes: `RepoEntry.spec_dir`, `root::resolve_repo_entries`, `access::allowed_worktree`.
- Produces, in `jam_factory_store::commit`:
  - `pub trait SessionFiles { fn list_files(&self, s: &SessionRef) -> Result<Vec<String>, StoreError>; fn read_file(&self, s: &SessionRef, path: &str) -> Result<FileRead, StoreError>; fn archive_session(&self, s: &SessionRef) -> Result<(), StoreError>; }`
  - `pub trait Git { fn git(&self, dir: &Path, mode: GitMode, args: &[&str]) -> Result<String, String>; }`
  - `pub struct SystemGit;` implementing `Git` with `GitMode::command()`, run in `dir`, giving stdout, or the trimmed stderr on failure.
  - `impl SessionFiles for Store` (the store crate's `Store`; `archive_session` drops the version).
  - `pub enum CommitError { Refused(String), Failed(String), NotArchived(String) }`, unchanged.
  - `pub fn committable(entry: &SessionEntry, spec_dirs: &BTreeMap<String, String>) -> bool`, unchanged.
  - `pub fn folder_name(...)`, unchanged.
  - `pub fn commit_and_archive(files: &dyn SessionFiles, spec_dirs: &BTreeMap<String, String>, git: &dyn Git, s: &SessionRef, today: &str) -> Result<String, CommitError>`. It returns the committed folder, such as `specs/2026-12-10-finalize-session`.
- Produces: MCP tool `commit_session` with `SessionArgs`. Reply: `{"folder": "<specDir>/<date>-<branch>"}`. Error codes: `refused`, `commit_failed`, `not_archived`, plus `forbidden` and `bad_config`.

- [ ] **Step 1: Move** `commit.rs` into the store crate with `git mv`. Replace its uses of core's `Store`, `Runner` and `RepoList` with `SessionFiles`, `Git` and the `spec_dirs` argument. Move `api::worktree` into it as a private helper. Its test fake implements `SessionFiles` and `Git`. Keep every existing test and its assertions; adapt only the setup.
- [ ] **Step 2: Run** `cargo test -p jam-factory-store commit`. Expected: PASS, with the same test names as before the move.
- [ ] **Step 3: Rewire the board.** In `api.rs`, `commit_archive` resolves `repos.spec_dirs()` (an error is `CommitError::Refused`), wraps its `&dyn Store` and `SystemRunner` in two private adapters that implement `SessionFiles` and `Git`, and ignores the returned folder. `list` keeps calling `committable`. HTTP codes stay: 204, 409 for `Refused`, 500 for the others.
- [ ] **Step 4: Run** `cargo test -p jam-board-core`. Expected: PASS, including `app/core/tests/server.rs`.
- [ ] **Step 5: Write the failing MCP tests** in `tools.rs`, with a configured checkout that has a commit and `"specDir": "specs"`, and a build session whose `worktree` is that checkout:
  - `commit_session_commits_and_archives`: the reply `folder` is `specs/{today}-{branch}`, `git log -1 --format=%s` is `docs: add the session files of {branch}`, and `session.json` holds `archived: true`.
  - `commit_session_without_spec_dir_is_refused`: code `refused`; the session stays live.
  - `commit_session_on_an_unconfigured_worktree_is_forbidden`: a session whose `worktree` was hand-edited to a temp folder gives `forbidden`, and the folder has no new commit.
- [ ] **Step 6: Implement** `async fn commit_session(&self, Parameters(args): Parameters<SessionArgs>) -> CallToolResult`. Order: check the worktree with the existing `worktree(store, home, s)` helper; resolve the spec folders from `resolve_repo_entries` (error: `ExcerptError::Config`); take `today` from `chrono::Local::now().format("%Y-%m-%d")`; call `commit_and_archive(store, &spec_dirs, &SystemGit, &s, &today)`. Map `CommitError` to a new `ExcerptError::Commit(CommitError)` whose codes are `refused`, `commit_failed` and `not_archived`. Tool description: "Commits the session's Markdown files to `{specDir}/{date}-{branch}` on its branch, then archives it, as Jam Board's Commit and archive does. Returns the `folder`. Fails with `refused` when nothing changed, `commit_failed` when the changes were undone, `not_archived` when the commit stays but the session is live, and `forbidden` when the session's worktree is not a configured checkout." Add `chrono` to `app/mcp/Cargo.toml` if it is missing.
- [ ] **Step 7: Add** `"commit_session"` to `TOOLS` in `stdio.rs` (sorted, length 15).
- [ ] **Step 8: Document** in the README **Commit and archive** section: "`/jam:finalize-session` runs the same commit through the `commit_session` tool."
- [ ] **Step 9: Run** `just build` in `app/`. Expected: PASS.

### Task 3: The `/jam:finalize-session` skill for Claude Code

**Files:**
- Create: `claude-plugin/skills/finalize-session/SKILL.md`
- Modify: `claude-plugin/skills/take/state.md` (`deferred.md` and `tasks.md` formats)
- Modify: `claude-plugin/skills/take/SKILL.md` (**Done**), `claude-plugin/skills/take/vibe.md` (**Done**)
- Modify: `README.md` (Commands table and a `/jam:finalize-session` section after the `/jam:feedback` one), `GLOSSARY.md`

**Interfaces:**
- Consumes: the tools `repo_config` and `commit_session` of Tasks 1 and 2, plus `list_sessions`, `read_file`, `list_files`, `edit_file`, `append_file`, `write_file`, `update_session`, `archive_session`.

- [ ] **Step 1: Write the skill.** Front matter, as `resume/SKILL.md` has it: `name: finalize-session`, `disable-model-invocation: true`, a one-sentence `description` ("Finish the branch: walk through the session's deferred entries, archive the session with its spec files, then write the PR description or squash-merge into the base, as the repo's prEnabled says. Never pushes."), `allowed-tools: Bash(git rev-parse *), Bash(git branch --show-current), Bash(git status *), Bash(git log *), Bash(date *), mcp__plugin_jam_jam-factory`, `effort: xhigh`. Header lines for the worktree, branch and HEAD, the read of `${CLAUDE_PLUGIN_ROOT}/skills/take/state.md`, and **Where things are** as in `take/SKILL.md`. Then one section per spec step: **Checks**, **Deferred walk**, **Archive**, **PR description**, **Squash merge**, **Rules**. Copy the behaviour from the spec's "The command" section, step by step, in the imperative. Ask every question with **AskUserQuestion**. Show the YAML and the commit message in full before any write or merge.
- [ ] **Step 2: Update `state.md`.** In the `deferred.md` format, add the optional line `- reviewed: yes` and one sentence: "`/jam:finalize-session` adds it when I keep the entry." Under `tasks.md`, add `deferred E{k}` to the `source` values. Add: "An entry or task ID is never reused, including after `/jam:finalize-session` removes the entry."
- [ ] **Step 3: Update both Done sections.** Replace "Remind me that the branch is ready for me to push, merge or open a PR." with "Tell me that `/jam:finalize-session` walks the deferred entries, archives the session and finishes the branch."
- [ ] **Step 4: Document.** README: a Commands table row and a short section that states the steps, `prEnabled`, `.nogit/pr-description.yaml` and the squash merge. `GLOSSARY.md`: add **Deferred walk** and **prEnabled** (or the term the glossary's config entries use) in the section that fits, one to three sentences each.
- [ ] **Step 5: Check.** `grep -rn "finalize-session" claude-plugin README.md GLOSSARY.md` lists the skill, both Done sections, the README and the glossary. Every tool the skill names exists in `app/mcp/src/tools.rs`.

### Task 4: Port the skill to Codex, Gemini and Antigravity

**Files:**
- Create: `codex-plugin/skills/finalize-session/SKILL.md`, `codex-plugin/skills/finalize-session/agents/openai.yaml`
- Create: `gemini-plugin/skills/finalize-session/SKILL.md`, `gemini-plugin/commands/finalize-session.toml`
- Create: `antigravity-plugin/skills/finalize-session/SKILL.md`
- Modify: `take/state.md`, `take/SKILL.md` and `take/vibe.md` in each of the three plugins

**Interfaces:**
- Consumes: the Claude Code files of Task 3.

- [ ] **Step 1: Port the skill.** Copy the Task 3 skill into each plugin. Apply the same substitutions the plugin's `resume/SKILL.md` applies to the Claude Code `resume/SKILL.md`: front matter fields, the argument line, the `!`-command header lines, the plugin root path and the MCP tool prefix (`mcp__jam-factory` for Codex). Use **ask the user** wording where the plugin's other skills do in place of **AskUserQuestion**.
- [ ] **Step 2: Add the wrappers.** Codex `agents/openai.yaml` as in `resume`. Gemini `commands/finalize-session.toml` as `resume.toml`, with the new description and skill name.
- [ ] **Step 3: Port the Task 3 edits** of `state.md` and both Done sections into each plugin.
- [ ] **Step 4: Check.** `diff claude-plugin/skills/take/state.md codex-plugin/skills/take/state.md` shows only the differences it showed before this task; the same for Gemini and Antigravity.
