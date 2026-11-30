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

//! The MCP tools, each one store call or one worktree excerpt appended to a session file.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use jam_factory_store::sessions::SESSION_FILE;
use jam_factory_store::{Category, SessionFilter, SessionRef, Store, StoreError};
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

    /// Returns a server on the default factory of `home`.
    fn server(home: &Path) -> FactoryServer {
        let store = Store::new(home.join(".jam-factory").join("factory"));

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
        let s = SessionRef::new("o", "r", "main", session["session"].as_str().unwrap()).unwrap();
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
}
