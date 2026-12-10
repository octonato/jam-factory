# Tasks: session-20261210-1821-a09016b

### T1: `prEnabled` and the `repo_config` tool
- source: plan task 1
- status: done
- commit: .@7aafd38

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

Global constraints: comments follow the comment rules in `~/.claude/CLAUDE.md` (one sentence, what the thing is or does). New Rust files start with the Apache license header. The config key is `prEnabled`; a missing field means `true`. Spec: `spec.md` of this session.

### T2: Shared commit-and-archive and the `commit_session` tool
- source: plan task 2
- status: done
- commit: .@f4a1c27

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

Global constraints: comments follow the comment rules in `~/.claude/CLAUDE.md`. New Rust files start with the Apache license header. Jam Board's Commit and archive keeps its behaviour, its HTTP codes and its tests. Spec: `spec.md` of this session.

### T3: The `/jam:finalize-session` skill for Claude Code
- source: plan task 3
- status: done
- commit: .@b570e8f

**Files:**
- Create: `claude-plugin/skills/finalize-session/SKILL.md`
- Modify: `claude-plugin/skills/take/state.md` (`deferred.md` and `tasks.md` formats)
- Modify: `claude-plugin/skills/take/SKILL.md` (**Done**), `claude-plugin/skills/take/vibe.md` (**Done**)
- Modify: `README.md` (Commands table and a `/jam:finalize-session` section after the `/jam:feedback` one), `GLOSSARY.md`

**Interfaces:**
- Consumes: the tools `repo_config` and `commit_session` of T1 and T2, plus `list_sessions`, `read_file`, `list_files`, `edit_file`, `append_file`, `write_file`, `update_session`, `archive_session`.

- [ ] **Step 1: Write the skill.** Front matter, as `resume/SKILL.md` has it: `name: finalize-session`, `disable-model-invocation: true`, a one-sentence `description` ("Finish the branch: walk through the session's deferred entries, archive the session with its spec files, then write the PR description or squash-merge into the base, as the repo's prEnabled says. Never pushes."), `allowed-tools: Bash(git rev-parse *), Bash(git branch --show-current), Bash(git status *), Bash(git log *), Bash(date *), mcp__plugin_jam_jam-factory`, `effort: xhigh`. Header lines for the worktree, branch and HEAD, the read of `${CLAUDE_PLUGIN_ROOT}/skills/take/state.md`, and **Where things are** as in `take/SKILL.md`. Then one section per spec step: **Checks**, **Deferred walk**, **Archive**, **PR description**, **Squash merge**, **Rules**. Copy the behaviour from the spec's "The command" section, step by step, in the imperative. Ask every question with **AskUserQuestion**. Show the YAML and the commit message in full before any write or merge.
- [ ] **Step 2: Update `state.md`.** In the `deferred.md` format, add the optional line `- reviewed: yes` and one sentence: "`/jam:finalize-session` adds it when I keep the entry." Under `tasks.md`, add `deferred E{k}` to the `source` values. Add: "An entry or task ID is never reused, including after `/jam:finalize-session` removes the entry."
- [ ] **Step 3: Update both Done sections.** Replace "Remind me that the branch is ready for me to push, merge or open a PR." with "Tell me that `/jam:finalize-session` walks the deferred entries, archives the session and finishes the branch."
- [ ] **Step 4: Document.** README: a Commands table row and a short section that states the steps, `prEnabled`, `.nogit/pr-description.yaml` and the squash merge. `GLOSSARY.md`: add **Deferred walk** and **prEnabled** (or the term the glossary's config entries use) in the section that fits, one to three sentences each.
- [ ] **Step 5: Check.** `grep -rn "finalize-session" claude-plugin README.md GLOSSARY.md` lists the skill, both Done sections, the README and the glossary. Every tool the skill names exists in `app/mcp/src/tools.rs`.

Global constraints: the PR description file is `.nogit/pr-description.yaml`, with the keys `title` and `description`. The skill never pushes, never deletes a branch or worktree, and merges only after I confirm. Docs follow the plain-English rules in `~/.claude/CLAUDE.md`. The spec's "The command" section is the source of the skill's behaviour: read `spec.md` of this session.

### T4: Port the skill to Codex, Gemini and Antigravity
- source: plan task 4
- status: done
- commit: .@745093f

**Files:**
- Create: `codex-plugin/skills/finalize-session/SKILL.md`, `codex-plugin/skills/finalize-session/agents/openai.yaml`
- Create: `gemini-plugin/skills/finalize-session/SKILL.md`, `gemini-plugin/commands/finalize-session.toml`
- Create: `antigravity-plugin/skills/finalize-session/SKILL.md`
- Modify: `take/state.md`, `take/SKILL.md` and `take/vibe.md` in each of the three plugins

**Interfaces:**
- Consumes: the Claude Code files of T3.

- [ ] **Step 1: Port the skill.** Copy the T3 skill into each plugin. Apply the same substitutions the plugin's `resume/SKILL.md` applies to the Claude Code `resume/SKILL.md`: front matter fields, the argument line, the `!`-command header lines, the plugin root path and the MCP tool prefix (`mcp__jam-factory` for Codex). Use **ask the user** wording where the plugin's other skills do in place of **AskUserQuestion**.
- [ ] **Step 2: Add the wrappers.** Codex `agents/openai.yaml` as in `resume`. Gemini `commands/finalize-session.toml` as `resume.toml`, with the new description and skill name.
- [ ] **Step 3: Port the T3 edits** of `state.md` and both Done sections into each plugin.
- [ ] **Step 4: Check.** `diff claude-plugin/skills/take/state.md codex-plugin/skills/take/state.md` shows only the differences it showed before this task; the same for Gemini and Antigravity.

### T5: Reject durable feedback checkpoints before finalizing
- source: round 1 F1
- status: done
- commit: .@841e16d

Location: claude-plugin/skills/finalize-session/SKILL.md:50 and the corresponding live-session checks in codex-plugin, gemini-plugin and antigravity-plugin.

Problem: Finalization checks the feedback journal but misses captured feedback that has not yet been attached to it. An interruption after capture leaves stage: done, null feedbackImport and completed tasks, so finalization archives the session while captured feedback remains unprocessed.

Suggested fix: List the session's files during the live-session checks in all four ports. Reject feedback-pending.md and round-{session.round + 1}/reviews/github-feedback.md, as well as a non-null feedbackImport, and direct the user to resume before the deferred walk or archive. Match the existing take/resume checkpoint checks. Do not treat old completed captures as pending.

Validation: inspect the three interrupted-import states and a completed older capture. The parent's full Rust tests, clippy and fmt checks passed; 523 dashboard tests passed on installed Node 22. Default Node 26 has a broken Homebrew dylib link. To run the full app gates, prepend /Users/renato/.local/share/mise/installs/node/22.23.2/bin to PATH when invoking just build. Do not change unrelated skill descriptions in this task.
