// Copyright 2026 Renato Cavalcanti
//
// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License at
//
//     http://www.apache.org/licenses/LICENSE-2.0
//
// Unless required by applicable law or agreed to in writing, software
// distributed under the License is distributed on an "AS IS" BASIS,
// WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
// See the License for the specific language governing permissions and
// limitations under the License.

//! The MCP tools, each one store call, one config read, one worktree excerpt appended to a session file, one journal write, or one commit and archive of a session.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use jam_factory_store::commit::{self, SystemGit};
use jam_factory_store::journal::{AgentUpdate, DevUpdate, JournalWrite};
use jam_factory_store::sessions::SESSION_FILE;
use jam_factory_store::{Category, SessionFilter, SessionRef, Store, StoreError, root};
use rmcp::handler::server::router::tool::ToolRouter;
use rmcp::handler::server::wrapper::Parameters;
use rmcp::model::{CallToolResult, ContentBlock, Implementation, ServerCapabilities, ServerConfig};
use rmcp::{ServerHandler, tool, tool_handler, tool_router};
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{Map, Value, json};

use crate::access;
use crate::excerpt::{self, ExcerptError, Worktree};

/// A session named by its org, its repo, its branch and its id.
#[derive(Debug, Deserialize, JsonSchema)]
pub struct SessionArgs {
    /// The org name.
    org: String,

    /// The repo name.
    repo: String,

    /// The last segment of the branch name.
    branch: String,

    /// The session id, such as `walk-20261104-0912-3f00486`.
    session: String,
}

/// A repo named by its org and its repo.
#[derive(Debug, Deserialize, JsonSchema)]
pub struct RepoArgs {
    /// The org name.
    org: String,

    /// The repo name.
    repo: String,
}

/// The arguments of `list_sessions`.
#[derive(Debug, Deserialize, JsonSchema)]
pub struct ListSessionsArgs {
    /// Lists only the sessions of this org.
    org: Option<String>,

    /// Lists only the sessions of this repo.
    repo: Option<String>,

    /// Lists only the sessions of this branch (last segment of its name).
    branch: Option<String>,

    /// Lists only the sessions of this category: `session`, `review`, `walk` or `lesson`.
    category: Option<String>,

    /// Lists the archived sessions too.
    #[serde(default)]
    include_archived: bool,
}

/// The arguments of `start_session`.
#[derive(Debug, Deserialize, JsonSchema)]
pub struct StartSessionArgs {
    /// The org name.
    org: String,

    /// The repo name.
    repo: String,

    /// The last segment of the branch name.
    branch: String,

    /// The category of the session: `session`, `review`, `walk` or `lesson`.
    category: String,

    /// The short sha of HEAD.
    head: String,

    /// The PR number of a review session. Only a review takes it.
    #[serde(default)]
    pr: Option<u64>,

    /// The first fields of `session.json`.
    fields: Map<String, Value>,
}

/// The arguments of `read_file`.
#[derive(Debug, Deserialize, JsonSchema)]
pub struct ReadFileArgs {
    #[serde(flatten)]
    session_args: SessionArgs,

    /// The path of the file, relative to the session folder.
    path: String,
}

/// The arguments of `write_file`.
#[derive(Debug, Deserialize, JsonSchema)]
pub struct WriteFileArgs {
    #[serde(flatten)]
    session_args: SessionArgs,

    /// The path of the file, relative to the session folder.
    path: String,

    /// The whole new content of the file.
    content: String,

    /// The current version of the file. Leave it out to create a new file.
    expected_version: Option<String>,
}

/// The arguments of `edit_file`.
#[derive(Debug, Deserialize, JsonSchema)]
pub struct EditFileArgs {
    #[serde(flatten)]
    session_args: SessionArgs,

    /// The path of the file, relative to the session folder.
    path: String,

    /// The text to replace. It must occur exactly once in the file.
    old_str: String,

    /// The text that replaces `old_str`.
    new_str: String,
}

/// The arguments of `append_file`.
#[derive(Debug, Deserialize, JsonSchema)]
pub struct AppendFileArgs {
    #[serde(flatten)]
    session_args: SessionArgs,

    /// The path of the file, relative to the session folder.
    path: String,

    /// The text to add at the end of the file.
    content: String,
}

/// The arguments of `append_diff`.
#[derive(Debug, Deserialize, JsonSchema)]
pub struct AppendDiffArgs {
    #[serde(flatten)]
    session_args: SessionArgs,

    /// The path of the file, relative to the session folder.
    path: String,

    /// The commit the diff starts from.
    base: String,

    /// The commit the diff ends at.
    head: String,

    /// The files to diff, relative to the worktree.
    files: Vec<String>,

    /// The `[start, end]` line ranges on the new side that a kept hunk must meet.
    lines: Option<Vec<[u32; 2]>>,
}

/// The arguments of `append_code`.
#[derive(Debug, Deserialize, JsonSchema)]
pub struct AppendCodeArgs {
    #[serde(flatten)]
    session_args: SessionArgs,

    /// The path of the file, relative to the session folder.
    path: String,

    /// The file to read, relative to the worktree.
    file: String,

    /// The first line to read, from 1.
    start: u32,

    /// The last line to read, inclusive.
    end: u32,

    /// The git ref to read the file at. Leave it out to read the worktree.
    #[serde(rename = "ref")]
    git_ref: Option<String>,
}

/// The arguments of `move_file`.
#[derive(Debug, Deserialize, JsonSchema)]
pub struct MoveFileArgs {
    #[serde(flatten)]
    session_args: SessionArgs,

    /// The path of the file to move, relative to the session folder.
    from: String,

    /// The new path of the file, relative to the session folder.
    to: String,
}

/// The arguments of `delete_file`.
#[derive(Debug, Deserialize, JsonSchema)]
pub struct DeleteFileArgs {
    #[serde(flatten)]
    session_args: SessionArgs,

    /// The path of the file, relative to the session folder.
    path: String,

    /// The current version of the file.
    expected_version: String,
}

/// The arguments of `update_session`.
#[derive(Debug, Deserialize, JsonSchema)]
pub struct UpdateSessionArgs {
    #[serde(flatten)]
    session_args: SessionArgs,

    /// The fields to merge into `session.json`.
    fields: Map<String, Value>,
}

/// The arguments of `journal_agent`.
#[derive(Debug, Deserialize, JsonSchema)]
pub struct JournalAgentArgs {
    #[serde(flatten)]
    session_args: SessionArgs,

    /// The title of the block. It applies only when the block opens.
    title: Option<String>,

    /// The request in one or two sentences. It applies only when the block opens.
    request: Option<String>,

    /// GitHub issue or PR URLs to add to the block's links.
    links: Option<Vec<String>>,

    /// Bullets to append to the block's Discussion.
    discussion: Option<Vec<String>>,

    /// Rebuilds the block's Deferred from `deferred.md` when `true`.
    deferred: Option<bool>,
}

/// The arguments of `journal_dev`.
#[derive(Debug, Deserialize, JsonSchema)]
pub struct JournalDevArgs {
    #[serde(flatten)]
    session_args: SessionArgs,

    /// What the session did, in one sentence.
    summary: String,

    /// GitHub issue or PR URLs to show on the dev line.
    links: Option<Vec<String>>,

    /// The review round of the line. Each round gets its own line.
    round: Option<u32>,
}

impl SessionArgs {
    fn session_ref(&self) -> Result<SessionRef, StoreError> {
        SessionRef::new(&self.org, &self.repo, &self.branch, &self.session)
    }
}

/// The MCP server of the factory folder.
pub struct FactoryServer {
    store: Arc<Store>,
    home: PathBuf,
    tool_router: ToolRouter<FactoryServer>,
}

impl FactoryServer {
    pub fn new(store: Store, home: PathBuf) -> FactoryServer {
        FactoryServer {
            store: Arc::new(store),
            home,
            tool_router: FactoryServer::tool_router(),
        }
    }

    /// Runs `call` on the store and returns its reply or error as a tool result.
    async fn run<F>(&self, call: F) -> CallToolResult
    where
        F: FnOnce(&Store) -> Result<Value, ExcerptError> + Send + 'static,
    {
        let store = Arc::clone(&self.store);

        let result = tokio::task::spawn_blocking(move || call(&store))
            .await
            .unwrap_or_else(|e| Err(StoreError::Io(e.to_string()).into()));

        match result {
            Ok(reply) => CallToolResult::success(vec![ContentBlock::text(reply.to_string())]),
            Err(error) => {
                CallToolResult::error(vec![ContentBlock::text(error_reply(&error).to_string())])
            }
        }
    }
}

#[tool_router]
impl FactoryServer {
    #[tool(
        description = "Lists sessions, each with `org`, `repo`, `branch`, `session`, `category` and its parsed `session.json`."
    )]
    async fn list_sessions(
        &self,
        Parameters(args): Parameters<ListSessionsArgs>,
    ) -> CallToolResult {
        self.run(move |store| {
            let filter = SessionFilter {
                org: args.org,
                repo: args.repo,
                branch: args.branch,
                category: args.category.as_deref().map(str::parse).transpose()?,
                include_archived: args.include_archived,
            };

            let sessions = store.list_sessions(&filter)?;
            Ok(json!({ "sessions": sessions }))
        })
        .await
    }

    #[tool(
        description = "Creates a session folder `{category}-{YYYYMMDD-HHMM}-{head}` on the branch, or `review-pr{pr}-{YYYYMMDD-HHMM}-{head}` for a review with `pr`, with `fields` in its `session.json`. A `lesson` also gets `assets/course.css` and `assets/quiz.js`. Returns `org`, `repo`, `branch`, `session` and the version. A branch holds at most one live `session` and one live `review`. Fails with `exists` when the branch already holds a live one of the category. Fails with `forbidden` when `fields.worktree` is not the main checkout of `org/repo` in `~/.jam-factory/config.json` or one of its linked worktrees."
    )]
    async fn start_session(
        &self,
        Parameters(args): Parameters<StartSessionArgs>,
    ) -> CallToolResult {
        let home = self.home.clone();

        self.run(move |store| {
            let category: Category = args.category.parse()?;

            access::check_session_fields(&home, &args.org, &args.repo, &args.fields)?;

            let started = store.start_session(
                &args.org,
                &args.repo,
                &args.branch,
                category,
                &args.head,
                args.pr,
                &args.fields,
            )?;

            let s = started.session;

            Ok(json!({
                "org": s.org(),
                "repo": s.repo(),
                "branch": s.branch(),
                "session": s.session(),
                "version": started.version,
            }))
        })
        .await
    }

    #[tool(description = "Lists every file in a session folder, recursively, as relative paths.")]
    async fn list_files(&self, Parameters(args): Parameters<SessionArgs>) -> CallToolResult {
        self.run(move |store| {
            let files = store.list_files(&args.session_ref()?)?;
            Ok(json!({ "files": files }))
        })
        .await
    }

    #[tool(
        description = "Returns the content and its version. The version is the lowercase hex SHA-256 of the file."
    )]
    async fn read_file(&self, Parameters(args): Parameters<ReadFileArgs>) -> CallToolResult {
        self.run(move |store| {
            let s = args.session_args.session_ref()?;
            let read = store.read_file(&s, &args.path)?;
            Ok(json!({ "content": read.content, "version": read.version }))
        })
        .await
    }

    #[tool(description = "Writes the whole file. The session must exist.")]
    async fn write_file(&self, Parameters(args): Parameters<WriteFileArgs>) -> CallToolResult {
        self.run(move |store| {
            let s = args.session_args.session_ref()?;
            let expected = args.expected_version.as_deref();
            let version = store.write_file(&s, &args.path, &args.content, expected)?;
            Ok(json!({ "version": version }))
        })
        .await
    }

    #[tool(description = "Replaces `old_str` with `new_str`.")]
    async fn edit_file(&self, Parameters(args): Parameters<EditFileArgs>) -> CallToolResult {
        self.run(move |store| {
            let s = args.session_args.session_ref()?;
            let version = store.edit_file(&s, &args.path, &args.old_str, &args.new_str)?;
            Ok(json!({ "version": version }))
        })
        .await
    }

    #[tool(
        description = "Appends `content` to the end of the file. Creates the file if missing. The session must exist."
    )]
    async fn append_file(&self, Parameters(args): Parameters<AppendFileArgs>) -> CallToolResult {
        self.run(move |store| {
            let s = args.session_args.session_ref()?;
            let version = store.append_file(&s, &args.path, &args.content)?;
            Ok(json!({ "version": version }))
        })
        .await
    }

    #[tool(
        description = "Appends the git diff of `files` from `base` to `head` in the session's worktree as a fenced diff block, keeping only the hunks that meet `lines` when given. Fails with `forbidden` when the session's worktree is not a configured main checkout or one of its linked worktrees."
    )]
    async fn append_diff(&self, Parameters(args): Parameters<AppendDiffArgs>) -> CallToolResult {
        let home = self.home.clone();

        self.run(move |store| {
            if args.files.is_empty() {
                return Err(ExcerptError::BadPath("files is empty".to_string()));
            }

            for file in &args.files {
                excerpt::check_repo_path(file)?;
            }

            let s = args.session_args.session_ref()?;
            let worktree = worktree(store, &home, &s)?;
            let diff = excerpt::git_diff(&worktree, &args.base, &args.head, &args.files)?;

            let body = match &args.lines {
                None => diff,
                Some(lines) => kept_hunks(&diff, lines)?,
            };

            let version = store.append_file(&s, &args.path, &excerpt::fence("diff", &body))?;
            Ok(json!({ "version": version }))
        })
        .await
    }

    #[tool(
        description = "Appends lines `start` to `end` of a worktree file, or of the file at `ref`, as a fenced code block. Fails with `forbidden` when the session's worktree is not a configured main checkout or one of its linked worktrees, or when the file resolves outside the worktree."
    )]
    async fn append_code(&self, Parameters(args): Parameters<AppendCodeArgs>) -> CallToolResult {
        let home = self.home.clone();

        self.run(move |store| {
            excerpt::check_repo_path(&args.file)?;

            let s = args.session_args.session_ref()?;
            let worktree = worktree(store, &home, &s)?;
            let git_ref = args.git_ref.as_deref();
            let body = excerpt::code_lines(&worktree, &args.file, args.start, args.end, git_ref)?;

            let info = format!(
                "{} path={} lines={}-{}",
                excerpt::language(&args.file),
                args.file,
                args.start,
                args.end
            );

            let version = store.append_file(&s, &args.path, &excerpt::fence(&info, &body))?;
            Ok(json!({ "version": version }))
        })
        .await
    }

    #[tool(description = "Renames a file inside one session folder.")]
    async fn move_file(&self, Parameters(args): Parameters<MoveFileArgs>) -> CallToolResult {
        self.run(move |store| {
            let s = args.session_args.session_ref()?;
            let version = store.move_file(&s, &args.from, &args.to)?;
            Ok(json!({ "version": version }))
        })
        .await
    }

    #[tool(description = "Deletes a file whose current version matches `expected_version`.")]
    async fn delete_file(&self, Parameters(args): Parameters<DeleteFileArgs>) -> CallToolResult {
        self.run(move |store| {
            let s = args.session_args.session_ref()?;
            store.delete_file(&s, &args.path, &args.expected_version)?;
            Ok(json!({}))
        })
        .await
    }

    #[tool(
        description = "Merges fields into an existing `session.json`. Sets `updated` to the current UTC time. Fails with `forbidden` when `fields.worktree` is not the main checkout of `org/repo` in `~/.jam-factory/config.json` or one of its linked worktrees."
    )]
    async fn update_session(
        &self,
        Parameters(args): Parameters<UpdateSessionArgs>,
    ) -> CallToolResult {
        let home = self.home.clone();

        self.run(move |store| {
            let s = args.session_args.session_ref()?;

            access::check_session_fields(&home, s.org(), s.repo(), &args.fields)?;

            let version = store.update_session(&s, &args.fields)?;
            Ok(json!({ "version": version }))
        })
        .await
    }

    #[tool(description = "Sets `archived: true` and `updated` in `session.json`.")]
    async fn archive_session(&self, Parameters(args): Parameters<SessionArgs>) -> CallToolResult {
        self.run(move |store| {
            let version = store.archive_session(&args.session_ref()?)?;
            Ok(json!({ "version": version }))
        })
        .await
    }

    #[tool(
        description = "Returns the `repos` entry of `org/repo` in `~/.jam-factory/config.json`: `location`, `github`, `specDir` and `prEnabled`, with their defaults. Fails with `not_found` when it has no entry."
    )]
    async fn repo_config(&self, Parameters(args): Parameters<RepoArgs>) -> CallToolResult {
        let home = self.home.clone();

        self.run(move |_| {
            let key = format!("{}/{}", args.org, args.repo);

            let entries = root::resolve_repo_entries(&home)
                .map_err(|error| ExcerptError::Config(error.to_string()))?;

            let Some(entry) = entries.into_iter().find(|entry| entry.key == key) else {
                return Err(StoreError::NotFound(format!("{key} has no repos entry")).into());
            };

            Ok(json!({
                "location": entry.location.display().to_string(),
                "github": entry.github,
                "specDir": entry.spec_dir,
                "prEnabled": entry.pr_enabled,
            }))
        })
        .await
    }

    #[tool(
        description = "Commits the session's Markdown files to `{specDir}/{date}-{branch}` on its branch, then archives it, as Jam Board's Commit and archive does. Returns the `folder`. Fails with `refused` when nothing changed, `commit_failed` when the changes were undone, `not_archived` when the commit stays but the session is live, and `forbidden` when the session's worktree is not a configured checkout."
    )]
    async fn commit_session(&self, Parameters(args): Parameters<SessionArgs>) -> CallToolResult {
        let home = self.home.clone();

        self.run(move |store| {
            let s = args.session_ref()?;
            worktree(store, &home, &s)?;

            let spec_dirs = spec_dirs(&home)?;
            let today = chrono::Local::now().format("%Y-%m-%d").to_string();

            let folder = commit::commit_and_archive(store, &spec_dirs, &SystemGit, &s, &today)?;
            Ok(json!({ "folder": folder }))
        })
        .await
    }

    #[tool(
        description = "Opens or updates the session's block in the agent journal under `{root}/{org}/_journal/`. The block stays in the agent journal of the day the session started. A write on a later day also adds a stub to that day's agent journal, once per day. `title` and `request` apply when the block opens. `links` adds GitHub issue or PR URLs once. `discussion` appends bullets. `deferred: true` rebuilds Deferred from `deferred.md`. Fails with `not_found` for an unknown session and `bad_journal` when a journal file has a broken frontmatter index."
    )]
    async fn journal_agent(
        &self,
        Parameters(args): Parameters<JournalAgentArgs>,
    ) -> CallToolResult {
        let home = self.home.clone();

        self.run(move |store| {
            let s = args.session_args.session_ref()?;
            let github = github_name(&home, s.org(), s.repo())?;

            let update = AgentUpdate {
                title: args.title,
                request: args.request,
                links: args.links.unwrap_or_default(),
                discussion: args.discussion.unwrap_or_default(),
                deferred: args.deferred.unwrap_or(false),
            };

            let written = store.journal_agent(&s, &github, &update, local_now())?;
            Ok(journal_reply(written))
        })
        .await
    }

    #[tool(
        description = "Writes the session's line in today's dev journal and links it to the session's agent block. With `round`, each review round gets its own line. Without it, the session gets one line per day. A second write on the same day replaces the line of the same round, or the line without a round. Opens the block first when it is missing. Fails like `journal_agent`."
    )]
    async fn journal_dev(&self, Parameters(args): Parameters<JournalDevArgs>) -> CallToolResult {
        let home = self.home.clone();

        self.run(move |store| {
            let s = args.session_args.session_ref()?;
            let github = github_name(&home, s.org(), s.repo())?;

            let update = DevUpdate {
                summary: args.summary,
                links: args.links.unwrap_or_default(),
                round: args.round,
            };

            let written = store.journal_dev(&s, &github, &update, local_now())?;
            Ok(journal_reply(written))
        })
        .await
    }
}

#[tool_handler(router = self.tool_router)]
impl ServerHandler for FactoryServer {
    fn get_info(&self) -> ServerConfig {
        let capabilities = ServerCapabilities::builder().enable_tools().build();
        let implementation = Implementation::new(env!("CARGO_PKG_NAME"), env!("CARGO_PKG_VERSION"));

        ServerConfig::new(capabilities).with_server_info(implementation)
    }
}

/// Returns the checked `worktree` of the `session.json` of `s`, when `allowed_worktree` accepts it.
fn worktree(store: &Store, home: &Path, s: &SessionRef) -> Result<Worktree, ExcerptError> {
    let session = store.read_file(s, SESSION_FILE)?;

    let data: Value = serde_json::from_str(&session.content)
        .map_err(|e| StoreError::BadJson(format!("{SESSION_FILE} does not parse: {e}")))?;

    let Some(worktree) = data.get("worktree").and_then(Value::as_str) else {
        return Err(StoreError::BadJson(format!("{SESSION_FILE} has no string worktree")).into());
    };

    let allowed = access::allowed_worktree(home, s.org(), s.repo(), Path::new(worktree))?;

    Ok(allowed)
}

/// Returns the `specDir` of each `repos` key in the config of `home` that has one.
fn spec_dirs(home: &Path) -> Result<BTreeMap<String, String>, ExcerptError> {
    let entries = root::resolve_repo_entries(home)
        .map_err(|error| ExcerptError::Config(error.to_string()))?;

    Ok(entries
        .into_iter()
        .filter_map(|entry| Some((entry.key, entry.spec_dir?)))
        .collect())
}

/// Returns the `github` of the `repos` entry of `org/repo` in the config of `home`, or `org/repo` when it has none.
fn github_name(home: &Path, org: &str, repo: &str) -> Result<String, ExcerptError> {
    let key = format!("{org}/{repo}");

    let entries = root::resolve_repo_entries(home)
        .map_err(|error| ExcerptError::Config(error.to_string()))?;

    let entry = entries.into_iter().find(|entry| entry.key == key);

    Ok(entry.map_or(key, |entry| entry.github))
}

/// Returns the current local date and time.
fn local_now() -> chrono::NaiveDateTime {
    chrono::Local::now().naive_local()
}

/// The JSON reply of a journal write.
fn journal_reply(written: JournalWrite) -> Value {
    json!({ "agent": written.agent, "dev": written.dev })
}

/// Returns the hunks of `diff` that meet `lines`, or `empty_diff` when none does.
fn kept_hunks(diff: &str, lines: &[[u32; 2]]) -> Result<String, ExcerptError> {
    let ranges: Vec<(u32, u32)> = lines.iter().map(|&[start, end]| (start, end)).collect();
    let kept = excerpt::filter_hunks(diff, &ranges);

    if kept.is_empty() {
        return Err(ExcerptError::EmptyDiff(format!(
            "No hunk of the diff meets the lines {lines:?}"
        )));
    }

    Ok(kept)
}

/// The JSON error reply of `error`.
fn error_reply(error: &ExcerptError) -> Value {
    let current_version = match error {
        ExcerptError::Store(StoreError::Conflict { current }) => Some(current.as_str()),
        _ => None,
    };

    json!({
        "code": error.code(),
        "message": error.to_string(),
        "current_version": current_version,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    use std::fs;
    use std::os::unix::fs::symlink;

    use serde::de::DeserializeOwned;

    use crate::access::tests::{checkout, home, linked};
    use crate::excerpt::tests::{commit, git, main_worktree, marker_script, set_diff_commands};

    const SECRET: &str = "top secret\n";

    const DEFERRED_MD: &str = "\
# Deferred: session-20261213-0931-ce1d6b0

### E1: Rate limit headers are missing on 429 replies
- round: 1 (F3)
- location: src/limit.rs:88
- issue: none

Clients cannot tell when to retry.

**Suggested fix:** Send `Retry-After` on every 429 reply.
";

    /// Returns the default factory root of `home`.
    fn factory_root(home: &Path) -> PathBuf {
        home.join(".jam-factory").join("factory")
    }

    /// Returns a server on the default factory of `home`.
    fn server(home: &Path) -> FactoryServer {
        let store = Store::new(factory_root(home));

        FactoryServer::new(store, home.to_path_buf())
    }

    fn params<T: DeserializeOwned>(value: Value) -> Parameters<T> {
        Parameters(serde_json::from_value(value).unwrap())
    }

    fn fields(value: Value) -> Map<String, Value> {
        match value {
            Value::Object(fields) => fields,
            _ => panic!("not an object: {value}"),
        }
    }

    /// Returns the JSON reply of `result`, or the code of its error.
    fn reply(result: CallToolResult) -> Result<Value, String> {
        let text = result
            .content
            .first()
            .and_then(ContentBlock::as_text)
            .map(|content| content.text.clone())
            .unwrap();

        let value: Value = serde_json::from_str(&text).unwrap();

        if result.is_error == Some(true) {
            Err(value["code"].as_str().unwrap().to_string())
        } else {
            Ok(value)
        }
    }

    /// Starts the session `o/r/main` through the store, with `worktree` in its `session.json`.
    fn stored_session(server: &FactoryServer, worktree: &Path) -> Value {
        let fields = fields(json!({ "worktree": worktree.to_str().unwrap() }));

        let started = server
            .store
            .start_session(
                "o",
                "r",
                "main",
                Category::Session,
                "3f00486",
                None,
                &fields,
            )
            .unwrap();

        json!({ "org": "o", "repo": "r", "branch": "main", "session": started.session.session() })
    }

    fn session_data(server: &FactoryServer, session: &Value) -> Value {
        let branch = session["branch"].as_str().unwrap();
        let s = SessionRef::new("o", "r", branch, session["session"].as_str().unwrap()).unwrap();
        let read = server.store.read_file(&s, SESSION_FILE).unwrap();

        serde_json::from_str(&read.content).unwrap()
    }

    fn session_files(server: &FactoryServer, session: &Value) -> Vec<String> {
        let s = SessionRef::new("o", "r", "main", session["session"].as_str().unwrap()).unwrap();

        server.store.list_files(&s).unwrap()
    }

    fn with(session: &Value, more: Value) -> Value {
        let mut merged = fields(session.clone());
        merged.extend(fields(more));

        Value::Object(merged)
    }

    /// Returns a temp home whose config gives `o/r` the spec folder `specs`.
    fn spec_home() -> tempfile::TempDir {
        let home = home(&[]);
        let config = json!({ "repos": { "o/r": { "specDir": "specs" } } });
        fs::write(
            home.path().join(".jam-factory/config.json"),
            config.to_string(),
        )
        .unwrap();

        home
    }

    /// Checks out the new branch `o/feature` in `dir`, with a local identity and no signing.
    fn feature_branch(dir: &Path) {
        git(dir, &["checkout", "-q", "-b", "o/feature"]);

        for (key, value) in [
            ("user.name", "t"),
            ("user.email", "t@t"),
            ("commit.gpgsign", "false"),
        ] {
            git(dir, &["config", key, value]);
        }
    }

    /// Starts the build session `o/r/feature` of the branch `o/feature` through the store, with `worktree` and a `spec.md`.
    fn build_session(server: &FactoryServer, worktree: &Path) -> Value {
        let fields = fields(json!({
            "flow": "build",
            "branch": "o/feature",
            "worktree": worktree.to_str().unwrap(),
        }));

        let started = server
            .store
            .start_session(
                "o",
                "r",
                "feature",
                Category::Session,
                "3f00486",
                None,
                &fields,
            )
            .unwrap();

        let s = started.session;
        server
            .store
            .write_file(&s, "spec.md", "# Spec\n", None)
            .unwrap();

        json!({ "org": "o", "repo": "r", "branch": "feature", "session": s.session() })
    }

    /// Returns the output of `git args` in the git repo `dir`, without its trailing newline.
    fn git_out(dir: &Path, args: &[&str]) -> String {
        let out = excerpt::git(&main_worktree(dir), args).unwrap();

        out.trim_end().to_string()
    }

    /// Returns a temp home whose config gives `acme/foo` the GitHub name `acme/acme-foo`.
    fn journal_home() -> tempfile::TempDir {
        let home = home(&[]);
        let config = json!({ "repos": { "acme/foo": { "github": "acme/acme-foo" } } });
        fs::write(
            home.path().join(".jam-factory/config.json"),
            config.to_string(),
        )
        .unwrap();

        home
    }

    /// Starts the build session `acme/foo/rate-limit` through the store.
    fn journal_session(server: &FactoryServer) -> Value {
        let fields = fields(json!({ "flow": "build" }));

        let started = server
            .store
            .start_session(
                "acme",
                "foo",
                "rate-limit",
                Category::Session,
                "ce1d6b0",
                None,
                &fields,
            )
            .unwrap();

        let s = started.session;
        json!({ "org": "acme", "repo": "foo", "branch": "rate-limit", "session": s.session() })
    }

    /// Returns the path of today's `kind` journal file of `acme`, relative to the factory root.
    fn today_journal(kind: &str) -> String {
        let today = chrono::Local::now();

        format!(
            "acme/_journal/{}/{}-acme-{kind}.md",
            today.format("%Y-%m"),
            today.format("%Y-%m-%d")
        )
    }

    /// Returns the text of the journal file at `path`, relative to the factory root of `home`.
    fn journal_file(home: &Path, path: &Value) -> String {
        fs::read_to_string(factory_root(home).join(path.as_str().unwrap())).unwrap()
    }

    fn start_args(worktree: &Path) -> Value {
        json!({
            "org": "o",
            "repo": "r",
            "branch": "main",
            "category": "session",
            "head": "3f00486",
            "fields": { "worktree": worktree.to_str().unwrap() },
        })
    }

    #[tokio::test]
    async fn start_session_with_the_home_folder_is_forbidden() {
        let home = home(&["o/r"]);
        checkout(home.path(), "o/r");
        let server = server(home.path());

        let result = server.start_session(params(start_args(home.path()))).await;

        assert_eq!(reply(result).unwrap_err(), "forbidden");

        let sessions = server
            .store
            .list_sessions(&SessionFilter::default())
            .unwrap();
        assert!(sessions.is_empty(), "{sessions:?}");
    }

    #[tokio::test]
    async fn start_session_with_a_configured_worktree_works() {
        let home = home(&["o/r"]);
        let main = checkout(home.path(), "o/r");
        let feature = linked(&main, "feature");
        let server = server(home.path());

        let started = server.start_session(params(start_args(&feature))).await;
        let session = reply(started).unwrap();

        assert_eq!(
            session_data(&server, &session)["worktree"],
            feature.to_str().unwrap()
        );
    }

    #[tokio::test]
    async fn update_session_to_tmp_is_forbidden() {
        let home = home(&["o/r"]);
        let main = checkout(home.path(), "o/r");
        let server = server(home.path());

        let started = server.start_session(params(start_args(&main))).await;
        let session = reply(started).unwrap();

        let update = with(&session, json!({ "fields": { "worktree": "/tmp" } }));
        let result = server.update_session(params(update)).await;

        assert_eq!(reply(result).unwrap_err(), "forbidden");
        assert_eq!(
            session_data(&server, &session)["worktree"],
            main.to_str().unwrap()
        );
    }

    #[tokio::test]
    async fn update_session_without_worktree_works_on_a_stale_session() {
        let home = home(&["o/r"]);
        checkout(home.path(), "o/r");
        let server = server(home.path());
        let session = stored_session(&server, home.path());

        let update = with(&session, json!({ "fields": { "stage": "plan" } }));
        let result = server.update_session(params(update)).await;

        assert!(reply(result).is_ok());
        assert_eq!(session_data(&server, &session)["stage"], "plan");
    }

    #[tokio::test]
    async fn append_code_on_a_hand_edited_worktree_is_forbidden() {
        let home = home(&["o/r"]);
        checkout(home.path(), "o/r");
        fs::write(home.path().join("secret.txt"), SECRET).unwrap();
        let server = server(home.path());
        let session = stored_session(&server, home.path());

        let code = json!({ "path": "notes.md", "file": "secret.txt", "start": 1, "end": 1 });
        let result = server.append_code(params(with(&session, code))).await;

        assert_eq!(reply(result).unwrap_err(), "forbidden");
        assert_eq!(session_files(&server, &session), [SESSION_FILE]);
    }

    #[tokio::test]
    async fn append_diff_on_a_hand_edited_worktree_is_forbidden() {
        let home = home(&["o/r"]);
        checkout(home.path(), "o/r");
        git(home.path(), &["init", "-q"]);
        commit(home.path(), "one\n");
        commit(home.path(), SECRET);
        let server = server(home.path());
        let session = stored_session(&server, home.path());

        let diff =
            json!({ "path": "notes.md", "base": "HEAD~1", "head": "HEAD", "files": ["f.txt"] });
        let result = server.append_diff(params(with(&session, diff))).await;

        assert_eq!(reply(result).unwrap_err(), "forbidden");
        assert_eq!(session_files(&server, &session), [SESSION_FILE]);
    }

    #[tokio::test]
    async fn append_code_and_diff_read_a_linked_worktree() {
        let home = home(&["o/r"]);
        let main = checkout(home.path(), "o/r");
        let feature = linked(&main, "feature");
        commit(&feature, "feature\n");
        let server = server(home.path());
        let session = stored_session(&server, &feature);

        let code =
            json!({ "path": "notes.md", "file": "f.txt", "start": 1, "end": 1, "ref": "HEAD" });
        let diff =
            json!({ "path": "notes.md", "base": "HEAD~1", "head": "HEAD", "files": ["f.txt"] });

        assert!(reply(server.append_code(params(with(&session, code))).await).is_ok());
        assert!(reply(server.append_diff(params(with(&session, diff))).await).is_ok());

        let s = SessionRef::new("o", "r", "main", session["session"].as_str().unwrap()).unwrap();
        let notes = server.store.read_file(&s, "notes.md").unwrap().content;

        assert!(notes.contains("\nfeature\n"), "{notes}");
        assert!(notes.contains("-one\n+feature\n"), "{notes}");
    }

    #[tokio::test]
    async fn append_diff_runs_no_textconv_driver_of_the_repo() {
        let home = home(&["o/r"]);
        let main = checkout(home.path(), "o/r");
        commit(&main, "two\n");
        let (script, marker) = marker_script(home.path());
        set_diff_commands(&main_worktree(&main), &script);
        let server = server(home.path());
        let session = stored_session(&server, &main);

        let diff =
            json!({ "path": "notes.md", "base": "HEAD~1", "head": "HEAD", "files": ["f.txt"] });

        assert!(reply(server.append_diff(params(with(&session, diff))).await).is_ok());
        assert!(!marker.exists());

        let s = SessionRef::new("o", "r", "main", session["session"].as_str().unwrap()).unwrap();
        let notes = server.store.read_file(&s, "notes.md").unwrap().content;

        assert!(notes.contains("-one\n+two\n"), "{notes}");
    }

    #[tokio::test]
    async fn append_code_through_a_symlinked_main_is_forbidden() {
        let home = home(&["o/r"]);
        fs::write(home.path().join("secret.txt"), SECRET).unwrap();
        let main = home.path().join("Sources/o/r/main");
        fs::create_dir_all(main.parent().unwrap()).unwrap();
        symlink(home.path(), &main).unwrap();
        let server = server(home.path());
        let session = stored_session(&server, &main);

        let code = json!({ "path": "notes.md", "file": "secret.txt", "start": 1, "end": 1 });
        let result = server.append_code(params(with(&session, code))).await;

        assert_eq!(reply(result).unwrap_err(), "forbidden");
        assert_eq!(session_files(&server, &session), [SESSION_FILE]);
    }

    #[tokio::test]
    async fn append_code_at_a_ref_through_a_git_file_is_forbidden() {
        let home = home(&["o/r"]);
        let main = checkout(home.path(), "o/r");
        let xy = checkout(home.path(), "x/y");
        commit(&xy, SECRET);

        let git_dir = main.join(".git");
        fs::remove_dir_all(&git_dir).unwrap();
        fs::write(&git_dir, format!("gitdir: {}\n", xy.join(".git").display())).unwrap();

        let server = server(home.path());
        let session = stored_session(&server, &main);

        let code =
            json!({ "path": "notes.md", "file": "f.txt", "start": 1, "end": 1, "ref": "HEAD" });
        let result = server.append_code(params(with(&session, code))).await;

        assert_eq!(reply(result).unwrap_err(), "forbidden");
        assert_eq!(session_files(&server, &session), [SESSION_FILE]);
    }

    #[tokio::test]
    async fn repo_config_gives_the_entry_with_defaults() {
        let home = home(&["o/r"]);
        let main = checkout(home.path(), "o/r");
        let server = server(home.path());

        let result = server
            .repo_config(params(json!({ "org": "o", "repo": "r" })))
            .await;

        assert_eq!(
            reply(result).unwrap(),
            json!({
                "location": main.to_str().unwrap(),
                "github": "o/r",
                "specDir": null,
                "prEnabled": true,
            })
        );
    }

    #[tokio::test]
    async fn repo_config_of_a_missing_repo_is_not_found() {
        let home = home(&["o/r"]);
        let server = server(home.path());

        let result = server
            .repo_config(params(json!({ "org": "x", "repo": "y" })))
            .await;

        assert_eq!(reply(result).unwrap_err(), "not_found");
    }

    #[tokio::test]
    async fn repo_config_with_a_bad_config_is_bad_config() {
        let home = home(&[]);
        fs::write(
            home.path().join(".jam-factory/config.json"),
            json!({ "repos": { "o/r": { "prEnabled": 3 } } }).to_string(),
        )
        .unwrap();
        let server = server(home.path());

        let result = server
            .repo_config(params(json!({ "org": "o", "repo": "r" })))
            .await;

        assert_eq!(reply(result).unwrap_err(), "bad_config");
    }

    #[tokio::test]
    async fn commit_session_commits_and_archives() {
        let home = spec_home();
        let main = checkout(home.path(), "o/r");
        feature_branch(&main);
        let server = server(home.path());
        let session = build_session(&server, &main);

        let result = server.commit_session(params(session.clone())).await;

        let today = chrono::Local::now().format("%Y-%m-%d");
        assert_eq!(
            reply(result).unwrap(),
            json!({ "folder": format!("specs/{today}-feature") })
        );
        assert_eq!(
            git_out(&main, &["log", "-1", "--format=%s"]),
            "docs: add the session files of feature"
        );
        assert_eq!(session_data(&server, &session)["archived"], true);
    }

    #[tokio::test]
    async fn commit_session_without_spec_dir_is_refused() {
        let home = home(&["o/r"]);
        let main = checkout(home.path(), "o/r");
        feature_branch(&main);
        let server = server(home.path());
        let session = build_session(&server, &main);

        let result = server.commit_session(params(session.clone())).await;

        assert_eq!(reply(result).unwrap_err(), "refused");
        assert!(!main.join("specs").exists());
        assert_eq!(session_data(&server, &session)["archived"], false);
    }

    #[tokio::test]
    async fn commit_session_on_an_unconfigured_worktree_is_forbidden() {
        let home = spec_home();
        checkout(home.path(), "o/r");
        let other = tempfile::tempdir().unwrap();
        git(other.path(), &["init", "-q"]);
        commit(other.path(), "one\n");
        feature_branch(other.path());
        let server = server(home.path());
        let session = build_session(&server, other.path());
        let before = git_out(other.path(), &["rev-parse", "HEAD"]);

        let result = server.commit_session(params(session.clone())).await;

        assert_eq!(reply(result).unwrap_err(), "forbidden");
        assert_eq!(git_out(other.path(), &["rev-parse", "HEAD"]), before);
        assert!(!other.path().join("specs").exists());
        assert_eq!(session_data(&server, &session)["archived"], false);
    }

    #[tokio::test]
    async fn journal_agent_opens_a_block() {
        let home = journal_home();
        let server = server(home.path());
        let session = journal_session(&server);

        let id = session["session"].as_str().unwrap();
        let s = SessionRef::new("acme", "foo", "rate-limit", id).unwrap();
        server
            .store
            .write_file(&s, "deferred.md", DEFERRED_MD, None)
            .unwrap();

        let update = json!({
            "title": "Add per-tenant rate limiting",
            "request": "Add a per-tenant rate limit to the public API.",
            "links": ["https://github.com/acme/foo/pull/42"],
            "deferred": true,
        });
        let result = server.journal_agent(params(with(&session, update))).await;
        let written = reply(result).unwrap();

        assert_eq!(
            written,
            json!({ "agent": today_journal("agent"), "dev": null })
        );

        let text = journal_file(home.path(), &written["agent"]);

        assert!(
            text.contains("\n## foo · rate-limit · Add per-tenant rate limiting\n"),
            "{text}"
        );
        assert!(
            text.contains("\n- links: [acme/foo#42](https://github.com/acme/foo/pull/42)\n"),
            "{text}"
        );
        assert!(
            text.contains("\n[Create issue](https://github.com/acme/acme-foo/issues/new?title="),
            "{text}"
        );
    }

    #[tokio::test]
    async fn journal_dev_writes_the_dev_line() {
        let home = journal_home();
        let server = server(home.path());
        let session = journal_session(&server);

        let update = json!({
            "summary": "Added per-tenant rate limiting.",
            "links": ["https://github.com/acme/foo/pull/42"],
        });
        let result = server.journal_dev(params(with(&session, update))).await;
        let written = reply(result).unwrap();

        assert_eq!(
            written,
            json!({ "agent": today_journal("agent"), "dev": today_journal("dev") })
        );

        let text = journal_file(home.path(), &written["dev"]);
        let line = " · **foo** `rate-limit` · Added per-tenant rate limiting. [acme/foo#42](https://github.com/acme/foo/pull/42) · [agent log](";
        let key = format!(
            "\n    foo/rate-limit/{}: ",
            session["session"].as_str().unwrap()
        );

        assert!(text.contains(line), "{text}");
        assert!(text.contains(&key), "{text}");
        assert!(text.ends_with("·%20rate-limit)\n"), "{text}");
        assert!(!text.contains("<!--"), "{text}");
    }

    #[tokio::test]
    async fn journal_dev_with_a_round_writes_one_line_per_round() {
        let home = journal_home();
        let server = server(home.path());
        let session = journal_session(&server);
        let id = session["session"].as_str().unwrap();

        let mut written = Value::Null;

        for round in [1, 2] {
            let update = json!({ "summary": format!("Reviewed round {round}."), "round": round });
            let result = server.journal_dev(params(with(&session, update))).await;
            written = reply(result).unwrap();
        }

        let text = journal_file(home.path(), &written["dev"]);

        for round in [1, 2] {
            let line = format!(" · **foo** `rate-limit` · Reviewed round {round}. · [agent log](");
            let key = format!("\n    foo/rate-limit/{id} round-{round}: ");

            assert!(text.contains(&line), "{text}");
            assert!(text.contains(&key), "{text}");
        }
    }

    #[tokio::test]
    async fn journal_agent_of_an_unknown_session_is_not_found() {
        let home = journal_home();
        let server = server(home.path());
        journal_session(&server);

        let missing = json!({
            "org": "acme",
            "repo": "foo",
            "branch": "rate-limit",
            "session": "session-20261213-0931-0000000",
        });
        let result = server.journal_agent(params(missing)).await;

        assert_eq!(reply(result).unwrap_err(), "not_found");
        assert!(!factory_root(home.path()).join("acme/_journal").exists());
    }

    #[tokio::test]
    async fn journal_agent_with_a_bad_config_is_bad_config() {
        let home = home(&[]);
        fs::write(
            home.path().join(".jam-factory/config.json"),
            json!({ "repos": { "acme/foo": { "prEnabled": 3 } } }).to_string(),
        )
        .unwrap();
        let server = server(home.path());
        let session = journal_session(&server);

        let result = server.journal_agent(params(session)).await;

        assert_eq!(reply(result).unwrap_err(), "bad_config");
        assert!(!factory_root(home.path()).join("acme/_journal").exists());
    }
}
