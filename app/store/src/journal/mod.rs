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

//! The daily agent and dev journals of each org, under `{root}/{org}/_journal/`.

pub mod day;
pub mod deferred;
pub mod index;
pub mod render;

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs;
use std::ops::Bound::{Excluded, Unbounded};
use std::path::{Path, PathBuf};

use chrono::{NaiveDate, NaiveDateTime};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::error::StoreError;
use crate::files::{self, Store};
use crate::journal::day::Kind;
use crate::journal::deferred::Deferred;
use crate::journal::index::Part;
use crate::journal::render::AgentBlock;
use crate::name::SessionRef;
use crate::sessions::SESSION_FILE;

pub const JOURNAL_DIR: &str = "_journal";
pub const JOURNAL_STATE_FILE: &str = "journal.json";
pub const JOURNAL_DAY_FIELD: &str = "journalDay";
pub const JOURNAL_LOCK_FILE: &str = ".lock";

const DEFERRED_FILE: &str = "deferred.md";
const FLOW_FIELD: &str = "flow";
const DEFAULT_FLOW: &str = "build";
const TIME_FORMAT: &str = "%H:%M";
const KINDS: [Kind; 2] = [Kind::Agent, Kind::Dev];

/// The fields of a `journal_agent` write.
#[derive(Debug, Clone, Default)]
pub struct AgentUpdate {
    pub title: Option<String>,
    pub request: Option<String>,
    pub links: Vec<String>,
    pub discussion: Vec<String>,
    pub deferred: bool,
}

/// The fields of a `journal_dev` write.
#[derive(Debug, Clone)]
pub struct DevUpdate {
    pub summary: String,
    pub links: Vec<String>,

    /// The review round of the line, or `None` for the session's line of the day.
    pub round: Option<u32>,
}

/// The journal files a write changed, relative to the factory root.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct JournalWrite {
    pub agent: String,
    pub dev: Option<String>,
}

/// The state of a session's agent block, kept in its `journal.json`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JournalState {
    pub day: NaiveDate,
    pub started: String,
    pub title: String,
    pub request: Option<String>,
    pub links: Vec<String>,
    pub discussion: Vec<String>,
    pub deferred: Vec<Deferred>,
    pub dev: Option<DevState>,
}

/// The dev entry of a session.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DevState {
    pub day: NaiveDate,
    pub time: String,
    pub summary: String,
    pub links: Vec<String>,
}

/// The update of one journal write.
#[derive(Debug, Clone, Copy)]
enum Update<'a> {
    Agent(&'a AgentUpdate),
    Dev(&'a DevUpdate),
}

/// The journal files of one write, read once and changed in memory until `write`.
struct Journal<'a> {
    dir: &'a Path,
    org: &'a str,
    days: HashMap<Kind, BTreeSet<NaiveDate>>,
    files: BTreeMap<PathBuf, JournalFile>,
}

/// The text of a journal file on disk, and its new text.
struct JournalFile {
    old: Option<String>,
    new: String,
}

impl Store {
    /// Opens or updates the agent block of the session `s` at the local time `now`.
    /// `github` is the `owner/name` of the repo that the create-issue links open.
    pub fn journal_agent(
        &self,
        s: &SessionRef,
        github: &str,
        update: &AgentUpdate,
        now: NaiveDateTime,
    ) -> Result<JournalWrite, StoreError> {
        self.journal_write(s, github, Update::Agent(update), now)
    }

    /// Writes the dev line of the session `s` at the local time `now`, and opens its agent block when missing.
    pub fn journal_dev(
        &self,
        s: &SessionRef,
        github: &str,
        update: &DevUpdate,
        now: NaiveDateTime,
    ) -> Result<JournalWrite, StoreError> {
        self.journal_write(s, github, Update::Dev(update), now)
    }

    /// Applies `update` to the journal state of `s`, then rewrites the journal files it touches.
    fn journal_write(
        &self,
        s: &SessionRef,
        github: &str,
        update: Update,
        now: NaiveDateTime,
    ) -> Result<JournalWrite, StoreError> {
        let dir = self.checked_dir(s)?;
        let session = session_fields(&self.read_file(s, SESSION_FILE)?.content)?;
        let flow = session
            .get(FLOW_FIELD)
            .and_then(Value::as_str)
            .unwrap_or(DEFAULT_FLOW);

        let journal_dir = self.root().join(s.org()).join(JOURNAL_DIR);
        files::contained(self.root(), &journal_dir)?;
        fs::create_dir_all(&journal_dir).map_err(|e| files::io_error(&journal_dir, e))?;

        let _journal_lock = files::lock_file(&journal_dir.join(JOURNAL_LOCK_FILE))?;

        let mut state = match self.read_state(s)? {
            Some(state) => state,
            None => new_state(s, update, now),
        };

        if let Update::Agent(u) = update
            && u.deferred
        {
            state.deferred = self.read_deferred(s)?;
        }

        apply(&mut state, update, now);

        let session_files = self.list_files(s)?;
        let today = now.date();
        let heading = render::heading(s.repo(), s.branch(), &state.title);
        let key = index::session_key(s.repo(), s.branch(), s.session());

        let block = render::agent_block(&AgentBlock {
            org: s.org(),
            day: state.day,
            repo: s.repo(),
            branch: s.branch(),
            session: s.session(),
            flow,
            github,
            state: &state,
            session_files: &session_files,
        });

        let mut journal = Journal::open(&journal_dir, s.org())?;

        journal.edit(state.day, Kind::Agent, |text| {
            index::upsert(text, Part::Entry, &key, &block)
        })?;

        if today != state.day {
            let stub = render::stub(s.org(), today, state.day, &heading);

            journal.edit(today, Kind::Agent, |text| {
                index::upsert(text, Part::Stub, &key, &stub)
            })?;
        }

        let dev = match (update, &state.dev) {
            (Update::Dev(u), Some(entry)) => {
                let dev_key = index::dev_key(&key, u.round);

                let line = render::dev_line(
                    s.org(),
                    entry.day,
                    &entry.time,
                    s.repo(),
                    s.branch(),
                    &entry.summary,
                    &entry.links,
                    state.day,
                    &heading,
                );

                journal.edit(entry.day, Kind::Dev, |text| {
                    index::upsert(text, Part::Dev, &dev_key, &line)
                })?;

                Some(root_path(s.org(), entry.day, Kind::Dev))
            }

            _ => None,
        };

        journal.write()?;
        self.write_state(s, &dir, &state)?;

        if !session.contains_key(JOURNAL_DAY_FIELD) {
            let mut fields = Map::new();
            fields.insert(
                JOURNAL_DAY_FIELD.to_string(),
                Value::String(state.day.to_string()),
            );

            self.update_session(s, &fields)?;
        }

        Ok(JournalWrite {
            agent: root_path(s.org(), state.day, Kind::Agent),
            dev,
        })
    }

    /// Returns the state in the `journal.json` of `s`, or `None` when it has none.
    fn read_state(&self, s: &SessionRef) -> Result<Option<JournalState>, StoreError> {
        let content = match self.read_file(s, JOURNAL_STATE_FILE) {
            Ok(read) => read.content,
            Err(StoreError::NotFound(_)) => return Ok(None),
            Err(e) => return Err(e),
        };

        serde_json::from_str(&content)
            .map(Some)
            .map_err(|e| StoreError::BadJson(format!("{JOURNAL_STATE_FILE} does not parse: {e}")))
    }

    /// Returns the entries of the `deferred.md` of `s`, or none when it has no such file.
    fn read_deferred(&self, s: &SessionRef) -> Result<Vec<Deferred>, StoreError> {
        match self.read_file(s, DEFERRED_FILE) {
            Ok(read) => Ok(deferred::parse(&read.content)),
            Err(StoreError::NotFound(_)) => Ok(Vec::new()),
            Err(e) => Err(e),
        }
    }

    /// Writes `state` to the `journal.json` of `s` in its folder `dir`, under the session lock.
    fn write_state(
        &self,
        s: &SessionRef,
        dir: &Path,
        state: &JournalState,
    ) -> Result<(), StoreError> {
        let text =
            serde_json::to_string_pretty(state).map_err(|e| StoreError::BadJson(e.to_string()))?;
        let path = dir.join(JOURNAL_STATE_FILE);

        let _lock = self.lock(s)?;
        files::contained(dir, &path)?;

        files::write_atomic(&path, format!("{text}\n").as_bytes())
    }
}

impl<'a> Journal<'a> {
    /// Returns the journal of `org` in `dir`, with the days of its existing files.
    fn open(dir: &'a Path, org: &'a str) -> Result<Journal<'a>, StoreError> {
        let mut days = HashMap::new();

        for kind in KINDS {
            let existing = day::existing_days(dir, org, kind)?;
            days.insert(kind, existing.into_iter().collect());
        }

        Ok(Journal {
            dir,
            org,
            days,
            files: BTreeMap::new(),
        })
    }

    /// Applies `change` to the text of the `kind` file of `day`, and creates the day when that file is missing.
    fn edit(
        &mut self,
        day: NaiveDate,
        kind: Kind,
        change: impl FnOnce(&str) -> Result<String, StoreError>,
    ) -> Result<(), StoreError> {
        if self.file(day, kind)?.is_none() {
            self.create_day(day)?;
        }

        let path = day::file_path(self.dir, self.org, day, kind);
        let file = self.file(day, kind)?.expect("the day has its files");
        file.new = change(&file.new).map_err(|e| in_file(&path, e))?;

        Ok(())
    }

    /// Returns the `kind` file of `day`, read and checked on first use, or `None` when it is missing.
    fn file(&mut self, day: NaiveDate, kind: Kind) -> Result<Option<&mut JournalFile>, StoreError> {
        let path = day::file_path(self.dir, self.org, day, kind);

        if !self.files.contains_key(&path) {
            let Some(text) = read_journal(self.dir, &path)? else {
                return Ok(None);
            };

            let file = JournalFile {
                old: Some(text.clone()),
                new: text,
            };

            self.files.insert(path.clone(), file);
        }

        Ok(self.files.get_mut(&path))
    }

    /// Adds each missing file of `day` with its header, and links the previous day of its kind to it.
    fn create_day(&mut self, day: NaiveDate) -> Result<(), StoreError> {
        for kind in KINDS {
            if self.file(day, kind)?.is_some() {
                continue;
            }

            let known = &self.days[&kind];
            let prev = known.range(..day).next_back().copied();
            let next = known.range((Excluded(day), Unbounded)).next().copied();

            let nav = day::nav_line(self.org, day, kind, prev, next);
            let header = day::header(self.org, day, kind, &nav);

            let file = JournalFile {
                old: None,
                new: index::new_file(&header, &nav)?,
            };

            let path = day::file_path(self.dir, self.org, day, kind);
            self.files.insert(path, file);
            self.days.entry(kind).or_default().insert(day);

            if let Some(prev) = prev {
                self.link_next(prev, kind, day)?;
            }
        }

        Ok(())
    }

    /// Sets `next` as the next day on the nav line of the `kind` file of `day`, and skips a file with a broken index or no nav line.
    fn link_next(&mut self, day: NaiveDate, kind: Kind, next: NaiveDate) -> Result<(), StoreError> {
        let prev = self.days[&kind].range(..day).next_back().copied();
        let nav = day::nav_line(self.org, day, kind, prev, Some(next));

        let file = match self.file(day, kind) {
            Ok(Some(file)) => file,
            Ok(None) | Err(StoreError::BadJournal(_)) => return Ok(()),
            Err(e) => return Err(e),
        };

        if let Ok(text) = index::replace_nav(&file.new, &nav) {
            file.new = text;
        }

        Ok(())
    }

    /// Writes each file whose text changed.
    fn write(&self) -> Result<(), StoreError> {
        for (path, file) in &self.files {
            if file.old.as_deref() != Some(file.new.as_str()) {
                files::write_atomic(path, file.new.as_bytes())?;
            }
        }

        Ok(())
    }
}

/// Returns the state of a new block of `s`, opened by `update` at `now`.
fn new_state(s: &SessionRef, update: Update, now: NaiveDateTime) -> JournalState {
    let (title, request) = match update {
        Update::Agent(u) => (u.title.as_deref(), u.request.clone()),
        Update::Dev(_) => (None, None),
    };

    let title = title
        .filter(|t| !render::one_line(t).is_empty())
        .unwrap_or(s.branch());

    JournalState {
        day: now.date(),
        started: time_of(now),
        title: title.to_string(),
        request,
        ..JournalState::default()
    }
}

/// Adds the links and the bullets of `update` to `state`, and sets its dev entry at `now`.
fn apply(state: &mut JournalState, update: Update, now: NaiveDateTime) {
    match update {
        Update::Agent(u) => {
            add_links(&mut state.links, &u.links);

            let bullets = u.discussion.iter().map(|b| render::one_line(b));
            state.discussion.extend(bullets.filter(|b| !b.is_empty()));
        }

        Update::Dev(u) => {
            add_links(&mut state.links, &u.links);

            let mut links = Vec::new();
            add_links(&mut links, &u.links);

            state.dev = Some(DevState {
                day: now.date(),
                time: time_of(now),
                summary: u.summary.clone(),
                links,
            });
        }
    }
}

/// Adds each of `new` to `links`, in order, unless it is empty or already there.
fn add_links(links: &mut Vec<String>, new: &[String]) {
    for link in new {
        let link = link.trim();

        if !link.is_empty() && !links.iter().any(|l| l == link) {
            links.push(link.to_string());
        }
    }
}

/// Returns the fields of the `session.json` text `content`.
fn session_fields(content: &str) -> Result<Map<String, Value>, StoreError> {
    match serde_json::from_str(content) {
        Ok(Value::Object(fields)) => Ok(fields),
        Ok(_) => Err(StoreError::BadJson(format!(
            "{SESSION_FILE} is not a JSON object"
        ))),
        Err(e) => Err(StoreError::BadJson(format!(
            "{SESSION_FILE} does not parse: {e}"
        ))),
    }
}

/// Returns the text of the journal file at `path` in `dir` after checking its index, or `None` when it is missing.
fn read_journal(dir: &Path, path: &Path) -> Result<Option<String>, StoreError> {
    files::contained(dir, path)?;

    let Some(bytes) = files::read(path)? else {
        return Ok(None);
    };

    let text = String::from_utf8(bytes)
        .map_err(|_| StoreError::Io(format!("{} is not UTF-8 text", path.display())))?;

    index::validate(&text).map_err(|e| in_file(path, e))?;

    Ok(Some(text))
}

/// Returns `e` with the path of the journal file at `path` in its message.
fn in_file(path: &Path, e: StoreError) -> StoreError {
    match e {
        StoreError::BadJournal(message) => {
            StoreError::BadJournal(format!("{}: {message}", path.display()))
        }
        other => other,
    }
}

/// Returns the path of the `kind` file of `org` on `day`, relative to the factory root.
fn root_path(org: &str, day: NaiveDate, kind: Kind) -> String {
    format!(
        "{org}/{JOURNAL_DIR}/{}/{}",
        day::month_dir(day),
        day::file_name(org, day, kind)
    )
}

/// Returns `now` as `HH:MM`.
fn time_of(now: NaiveDateTime) -> String {
    now.format(TIME_FORMAT).to_string()
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::fmt::Debug;
    use std::sync::Barrier;
    use std::thread;

    use serde_json::json;
    use tempfile::TempDir;

    use super::*;

    const ORG: &str = "acme";
    const GITHUB: &str = "acme/foo";
    const SESSION: &str = "session-20261213-0931-ce1d6b0";
    const KEY: &str = "foo/rate-limit/session-20261213-0931-ce1d6b0";
    const PR: &str = "https://github.com/acme/foo/pull/42";
    const ISSUE: &str = "https://github.com/acme/foo/issues/40";
    const TITLE: &str = "Add per-tenant rate limiting";
    const REQUEST: &str = "Add a per-tenant rate limit to the public API.";
    const HEADING: &str = "foo · rate-limit · Add per-tenant rate limiting";
    const AGENT_13: &str = "acme/_journal/2026-12/2026-12-13-acme-agent.md";
    const DEV_13: &str = "acme/_journal/2026-12/2026-12-13-acme-dev.md";

    const AGENT_HEADER_13: &str = "\
# acme · agent journal · 2026-12-13

[dev journal](2026-12-13-acme-dev.md)
";

    const DEV_HEADER_13: &str = "\
# acme · dev journal · 2026-12-13

[agent journal](2026-12-13-acme-agent.md)
";

    const DEFERRED_MD: &str = "\
# Deferred: session-20261213-0931-ce1d6b0

### E1: Rate limit headers are missing on 429 replies
- round: 1 (F3)
- location: src/limit.rs:88
- issue: none
- reviewed: yes

Clients cannot tell when to retry.

**Suggested fix:** Send `Retry-After` on every 429 reply.

### E2: Token bucket refill drifts
- round: 2 (F1)
- location: src/bucket.rs:12
- issue: https://github.com/acme/foo/issues/51

The refill uses wall-clock time.

**Suggested fix:** Use a monotonic clock.
";

    const ONLY_E2_MD: &str = "\
# Deferred: session-20261213-0931-ce1d6b0

### E2: Token bucket refill drifts
- round: 2 (F1)
- location: src/bucket.rs:12
- issue: https://github.com/acme/foo/issues/51

The refill uses wall-clock time.

**Suggested fix:** Use a monotonic clock.
";

    fn store() -> (TempDir, Store) {
        let root = tempfile::tempdir().unwrap();
        let store = Store::new(root.path().to_path_buf());
        (root, store)
    }

    /// Creates the session `id` of the repo `foo` on `branch`, with `data` as its `session.json`.
    fn start(store: &Store, branch: &str, id: &str, data: Value) -> SessionRef {
        let s = SessionRef::new(ORG, "foo", branch, id).unwrap();
        fs::create_dir_all(store.dir(&s)).unwrap();

        let text = format!("{}\n", serde_json::to_string_pretty(&data).unwrap());
        store.write_file(&s, SESSION_FILE, &text, None).unwrap();

        s
    }

    /// Creates the session `SESSION` on the branch `rate-limit`, with no `flow`.
    fn session(store: &Store) -> SessionRef {
        start(store, "rate-limit", SESSION, json!({ "id": SESSION }))
    }

    fn key(s: &SessionRef) -> String {
        index::session_key(s.repo(), s.branch(), s.session())
    }

    fn at(text: &str) -> NaiveDateTime {
        NaiveDateTime::parse_from_str(text, "%Y-%m-%d %H:%M").unwrap()
    }

    fn date(text: &str) -> NaiveDate {
        NaiveDate::parse_from_str(text, "%Y-%m-%d").unwrap()
    }

    fn strings(items: &[&str]) -> Vec<String> {
        items.iter().map(|i| i.to_string()).collect()
    }

    fn opening(links: &[&str]) -> AgentUpdate {
        AgentUpdate {
            title: Some(TITLE.to_string()),
            request: Some(REQUEST.to_string()),
            links: strings(links),
            ..AgentUpdate::default()
        }
    }

    fn discussion(bullets: &[&str]) -> AgentUpdate {
        AgentUpdate {
            discussion: strings(bullets),
            ..AgentUpdate::default()
        }
    }

    fn rebuild_deferred() -> AgentUpdate {
        AgentUpdate {
            deferred: true,
            ..AgentUpdate::default()
        }
    }

    fn dev(summary: &str, links: &[&str]) -> DevUpdate {
        DevUpdate {
            summary: summary.to_string(),
            links: strings(links),
            round: None,
        }
    }

    fn dev_round(summary: &str, round: u32) -> DevUpdate {
        DevUpdate {
            round: Some(round),
            ..dev(summary, &[])
        }
    }

    /// Returns the path of the `kind` file of `day`.
    fn path(store: &Store, day: &str, kind: Kind) -> PathBuf {
        let dir = store.root().join(ORG).join(JOURNAL_DIR);

        day::file_path(&dir, ORG, date(day), kind)
    }

    /// Returns the text of the `kind` file of `day`, with its frontmatter.
    fn raw(store: &Store, day: &str, kind: Kind) -> String {
        fs::read_to_string(path(store, day, kind)).unwrap()
    }

    /// Returns the body of the `kind` file of `day`, after its frontmatter.
    fn journal(store: &Store, day: &str, kind: Kind) -> String {
        body(&raw(store, day, kind)).to_string()
    }

    /// Returns the text of `text` after its frontmatter.
    fn body(text: &str) -> &str {
        let (_, body) = text
            .strip_prefix("---\n")
            .and_then(|t| t.split_once("\n---\n"))
            .unwrap();

        body
    }

    /// Returns the nav line of the body `text`.
    fn nav(text: &str) -> &str {
        text.lines().nth(2).unwrap()
    }

    fn state(store: &Store, s: &SessionRef) -> JournalState {
        let content = store.read_file(s, JOURNAL_STATE_FILE).unwrap().content;
        serde_json::from_str(&content).unwrap()
    }

    fn session_json(store: &Store, s: &SessionRef) -> Map<String, Value> {
        let content = store.read_file(s, SESSION_FILE).unwrap().content;
        serde_json::from_str(&content).unwrap()
    }

    fn code<T: Debug>(result: Result<T, StoreError>) -> &'static str {
        result.unwrap_err().code()
    }

    /// Returns the bytes of each file under `dir`, by path.
    fn snapshot(dir: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
        let mut found = BTreeMap::new();

        for entry in fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();

            if path.is_dir() {
                found.extend(snapshot(&path));
            } else {
                found.insert(path.clone(), fs::read(&path).unwrap());
            }
        }

        found
    }

    #[test]
    fn first_write_opens_the_block_and_sets_journal_day() {
        let (_root, store) = store();
        let s = session(&store);
        store.write_file(&s, "request.md", REQUEST, None).unwrap();

        let written = store
            .journal_agent(&s, GITHUB, &opening(&[PR]), at("2026-12-13 09:31"))
            .unwrap();

        assert_eq!(
            written,
            JournalWrite {
                agent: AGENT_13.to_string(),
                dev: None,
            }
        );

        let request = format!("../../foo/sessions/rate-limit/{SESSION}/request.md");

        assert_eq!(
            journal(&store, "2026-12-13", Kind::Agent),
            format!(
                "\
{AGENT_HEADER_13}
## {HEADING}

- type: build · started 09:31
- session: [request]({request})
- links: [acme/foo#42]({PR})

{REQUEST}

---
"
            )
        );
        assert!(raw(&store, "2026-12-13", Kind::Agent).starts_with(&format!(
            "\
---
jam:
  nav: '[dev journal](2026-12-13-acme-dev.md)'
  entries:
    {KEY}: '## {HEADING}'
---
"
        )));
        assert_eq!(journal(&store, "2026-12-13", Kind::Dev), DEV_HEADER_13);

        let month = store.root().join(AGENT_13).parent().unwrap().to_path_buf();
        assert_eq!(fs::read_to_string(month.join(&request)).unwrap(), REQUEST);

        assert_eq!(session_json(&store, &s)[JOURNAL_DAY_FIELD], "2026-12-13");
        assert_eq!(state(&store, &s).day, date("2026-12-13"));
        assert_eq!(state(&store, &s).started, "09:31");
    }

    #[test]
    fn a_later_write_leaves_session_json_alone() {
        let (_root, store) = store();
        let s = session(&store);

        store
            .journal_agent(&s, GITHUB, &opening(&[]), at("2026-12-13 09:31"))
            .unwrap();
        let before = store.read_file(&s, SESSION_FILE).unwrap();

        store
            .journal_agent(&s, GITHUB, &discussion(&["Two."]), at("2026-12-15 10:00"))
            .unwrap();

        assert_eq!(store.read_file(&s, SESSION_FILE).unwrap(), before);
    }

    #[test]
    fn the_type_comes_from_the_flow() {
        let (_root, store) = store();

        for flow in ["vibe", "review"] {
            let id = format!("session-{flow}");
            let s = start(&store, flow, &id, json!({ "flow": flow }));

            store
                .journal_agent(&s, GITHUB, &opening(&[]), at("2026-12-13 09:31"))
                .unwrap();

            let text = journal(&store, "2026-12-13", Kind::Agent);
            let line = format!("\n- type: {flow} · started 09:31\n");

            assert!(text.contains(&line), "{text}");
        }
    }

    #[test]
    fn updates_append_discussion_and_add_links_once() {
        let (_root, store) = store();
        let s = session(&store);

        store
            .journal_agent(&s, GITHUB, &opening(&[PR]), at("2026-12-13 09:31"))
            .unwrap();

        let second = AgentUpdate {
            title: Some("Another title".to_string()),
            request: Some("Another request.".to_string()),
            links: strings(&[PR, ISSUE, PR]),
            discussion: strings(&["We picked a token bucket.", "It refills\nper second."]),
            deferred: false,
        };

        store
            .journal_agent(&s, GITHUB, &second, at("2026-12-13 10:00"))
            .unwrap();
        store
            .journal_agent(&s, GITHUB, &discussion(&["Third."]), at("2026-12-13 11:00"))
            .unwrap();

        let text = journal(&store, "2026-12-13", Kind::Agent);
        let links = format!("\n- links: [acme/foo#42]({PR}) · [acme/foo#40]({ISSUE})\n");

        assert!(text.contains(&format!("\n## {HEADING}\n")), "{text}");
        assert!(text.contains(&format!("\n\n{REQUEST}\n\n")), "{text}");
        assert!(!text.contains("Another"), "{text}");
        assert!(text.contains(&links), "{text}");
        assert!(
            text.contains(
                "\n### Discussion\n- We picked a token bucket.\n- It refills per second.\n- Third.\n"
            ),
            "{text}"
        );
        assert_eq!(state(&store, &s).links, strings(&[PR, ISSUE]));
    }

    #[test]
    fn deferred_true_rebuilds_from_deferred_md() {
        let (_root, store) = store();
        let s = session(&store);
        store
            .write_file(&s, "deferred.md", DEFERRED_MD, None)
            .unwrap();

        store
            .journal_agent(&s, GITHUB, &rebuild_deferred(), at("2026-12-13 09:31"))
            .unwrap();

        let text = journal(&store, "2026-12-13", Kind::Agent);

        assert!(
            text.contains("\n### Deferred\n#### Rate limit headers are missing on 429 replies\n"),
            "{text}"
        );
        assert!(
            text.contains("\n[Create issue](https://github.com/acme/foo/issues/new?title="),
            "{text}"
        );
        assert!(
            text.contains(
                "\
#### Token bucket refill drifts
The refill uses wall-clock time.

- location: `src/bucket.rs:12`
- suggested fix: Use a monotonic clock.

Issue: [acme/foo#51](https://github.com/acme/foo/issues/51)
"
            ),
            "{text}"
        );

        fs::write(store.dir(&s).join("deferred.md"), ONLY_E2_MD).unwrap();

        store
            .journal_agent(&s, GITHUB, &rebuild_deferred(), at("2026-12-13 10:00"))
            .unwrap();

        let text = journal(&store, "2026-12-13", Kind::Agent);

        assert!(!text.contains("Rate limit headers"), "{text}");
        assert!(
            text.contains("\n### Deferred\n#### Token bucket refill drifts\n"),
            "{text}"
        );
        assert_eq!(state(&store, &s).deferred.len(), 1);
    }

    #[test]
    fn deferred_true_without_the_file_empties_it() {
        let (_root, store) = store();
        let s = session(&store);
        store
            .write_file(&s, "deferred.md", DEFERRED_MD, None)
            .unwrap();

        store
            .journal_agent(&s, GITHUB, &rebuild_deferred(), at("2026-12-13 09:31"))
            .unwrap();
        store
            .journal_agent(&s, GITHUB, &discussion(&["One."]), at("2026-12-13 10:00"))
            .unwrap();

        assert!(journal(&store, "2026-12-13", Kind::Agent).contains("\n### Deferred\n"));

        fs::remove_file(store.dir(&s).join("deferred.md")).unwrap();

        store
            .journal_agent(&s, GITHUB, &rebuild_deferred(), at("2026-12-13 11:00"))
            .unwrap();

        let text = journal(&store, "2026-12-13", Kind::Agent);

        assert!(!text.contains("Deferred"), "{text}");
        assert!(text.contains("\n### Discussion\n- One.\n"), "{text}");
        assert!(state(&store, &s).deferred.is_empty());
    }

    #[test]
    fn a_later_day_adds_one_stub_and_keeps_content_on_the_start_day() {
        let (_root, store) = store();
        let s = session(&store);

        store
            .journal_agent(&s, GITHUB, &opening(&[]), at("2026-12-13 09:31"))
            .unwrap();

        for (bullet, now) in [("Two.", "2026-12-15 10:00"), ("Three.", "2026-12-15 11:00")] {
            let written = store
                .journal_agent(&s, GITHUB, &discussion(&[bullet]), at(now))
                .unwrap();

            assert_eq!(written.agent, AGENT_13);
        }

        assert_eq!(
            journal(&store, "2026-12-15", Kind::Agent),
            format!(
                "\
# acme · agent journal · 2026-12-15

[← 2026-12-13](2026-12-13-acme-agent.md) · [dev journal](2026-12-15-acme-dev.md)

- {HEADING}, continued → [2026-12-13](2026-12-13-acme-agent.md#foo%20·%20rate-limit%20·%20Add%20per-tenant%20rate%20limiting)
"
            )
        );

        let start_day = journal(&store, "2026-12-13", Kind::Agent);

        assert_eq!(start_day.matches(&format!("\n## {HEADING}\n")).count(), 1);
        assert!(
            start_day.contains("\n### Discussion\n- Two.\n- Three.\n"),
            "{start_day}"
        );
        assert_eq!(session_json(&store, &s)[JOURNAL_DAY_FIELD], "2026-12-13");
    }

    #[test]
    fn a_new_day_links_to_the_previous_day_and_back() {
        let (_root, store) = store();
        let first = session(&store);
        let second = start(&store, "audit", "session-2", json!({}));

        store
            .journal_agent(&first, GITHUB, &opening(&[]), at("2026-11-30 09:00"))
            .unwrap();
        store
            .journal_agent(&second, GITHUB, &opening(&[]), at("2026-12-01 09:00"))
            .unwrap();

        assert_eq!(
            nav(&journal(&store, "2026-11-30", Kind::Agent)),
            "[dev journal](2026-11-30-acme-dev.md) · [2026-12-01 →](../2026-12/2026-12-01-acme-agent.md)"
        );
        assert_eq!(
            nav(&journal(&store, "2026-11-30", Kind::Dev)),
            "[agent journal](2026-11-30-acme-agent.md) · [2026-12-01 →](../2026-12/2026-12-01-acme-dev.md)"
        );
        assert_eq!(
            nav(&journal(&store, "2026-12-01", Kind::Agent)),
            "[← 2026-11-30](../2026-11/2026-11-30-acme-agent.md) · [dev journal](2026-12-01-acme-dev.md)"
        );
        assert_eq!(
            nav(&journal(&store, "2026-12-01", Kind::Dev)),
            "[← 2026-11-30](../2026-11/2026-11-30-acme-dev.md) · [agent journal](2026-12-01-acme-agent.md)"
        );
        assert!(
            raw(&store, "2026-11-30", Kind::Agent).contains(
                "\n  nav: '[dev journal](2026-11-30-acme-dev.md) · [2026-12-01 →](../2026-12/2026-12-01-acme-agent.md)'\n"
            )
        );

        let november = raw(&store, "2026-11-30", Kind::Agent);

        store
            .journal_agent(
                &second,
                GITHUB,
                &discussion(&["More."]),
                at("2026-12-02 09:00"),
            )
            .unwrap();

        assert_eq!(
            nav(&journal(&store, "2026-12-01", Kind::Agent)),
            "[← 2026-11-30](../2026-11/2026-11-30-acme-agent.md) · [dev journal](2026-12-01-acme-dev.md) · [2026-12-02 →](2026-12-02-acme-agent.md)"
        );
        assert_eq!(raw(&store, "2026-11-30", Kind::Agent), november);
    }

    #[test]
    fn journal_files_hold_no_html_comments() {
        let (_root, store) = store();
        let s = session(&store);
        store
            .write_file(&s, "deferred.md", DEFERRED_MD, None)
            .unwrap();

        let first = AgentUpdate {
            discussion: strings(&["One."]),
            deferred: true,
            ..opening(&[PR])
        };

        store
            .journal_agent(&s, GITHUB, &first, at("2026-12-13 09:31"))
            .unwrap();
        store
            .journal_dev(&s, GITHUB, &dev("First.", &[PR]), at("2026-12-13 16:40"))
            .unwrap();
        store
            .journal_dev(
                &s,
                GITHUB,
                &dev("Second.", &[ISSUE]),
                at("2026-12-15 10:00"),
            )
            .unwrap();

        assert!(index::has(
            &raw(&store, "2026-12-13", Kind::Agent),
            Part::Entry,
            KEY
        ));
        assert!(index::has(
            &raw(&store, "2026-12-15", Kind::Agent),
            Part::Stub,
            KEY
        ));
        assert!(index::has(
            &raw(&store, "2026-12-15", Kind::Dev),
            Part::Dev,
            KEY
        ));

        for day in ["2026-12-13", "2026-12-15"] {
            for kind in KINDS {
                let text = raw(&store, day, kind);

                assert!(!text.contains("<!--"), "{text}");
                assert!(!text.contains("-->"), "{text}");
            }
        }
    }

    #[test]
    fn journal_dev_writes_the_line_and_the_dev_entry_line() {
        let (_root, store) = store();
        let s = session(&store);

        store
            .journal_agent(&s, GITHUB, &opening(&[PR]), at("2026-12-13 09:31"))
            .unwrap();

        let update = dev("Added per-tenant rate limiting.", &[PR]);
        let written = store
            .journal_dev(&s, GITHUB, &update, at("2026-12-13 16:40"))
            .unwrap();

        assert_eq!(
            written,
            JournalWrite {
                agent: AGENT_13.to_string(),
                dev: Some(DEV_13.to_string()),
            }
        );

        assert_eq!(
            journal(&store, "2026-12-13", Kind::Dev),
            format!(
                "{DEV_HEADER_13}\n- 16:40 · **foo** `rate-limit` · Added per-tenant rate limiting. [acme/foo#42]({PR}) · [agent log](2026-12-13-acme-agent.md#foo%20·%20rate-limit%20·%20Add%20per-tenant%20rate%20limiting)\n"
            )
        );

        let text = journal(&store, "2026-12-13", Kind::Agent);
        let meta = format!(
            "\n- links: [acme/foo#42]({PR})\n- dev entry: [16:40](2026-12-13-acme-dev.md)\n"
        );

        assert!(text.contains(&meta), "{text}");
    }

    #[test]
    fn journal_dev_opens_a_missing_block() {
        let (_root, store) = store();
        let s = session(&store);

        store
            .journal_dev(&s, GITHUB, &dev("Done.", &[ISSUE]), at("2026-12-13 16:40"))
            .unwrap();

        let agent_text = journal(&store, "2026-12-13", Kind::Agent);
        let dev_text = journal(&store, "2026-12-13", Kind::Dev);

        assert!(
            agent_text.contains("\n## foo · rate-limit · rate-limit\n"),
            "{agent_text}"
        );
        assert!(
            agent_text.contains("\n- type: build · started 16:40\n"),
            "{agent_text}"
        );
        assert!(
            agent_text.contains(&format!("\n- links: [acme/foo#40]({ISSUE})\n")),
            "{agent_text}"
        );
        assert!(dev_text.contains(" · Done. [acme/foo#40]"), "{dev_text}");
        assert_eq!(session_json(&store, &s)[JOURNAL_DAY_FIELD], "2026-12-13");
    }

    #[test]
    fn journal_dev_twice_on_one_day_replaces_the_line() {
        let (_root, store) = store();
        let s = session(&store);

        store
            .journal_agent(&s, GITHUB, &opening(&[]), at("2026-12-13 09:31"))
            .unwrap();
        store
            .journal_dev(&s, GITHUB, &dev("First.", &[]), at("2026-12-13 16:40"))
            .unwrap();
        store
            .journal_dev(
                &s,
                GITHUB,
                &dev("Second.", &[ISSUE]),
                at("2026-12-13 17:05"),
            )
            .unwrap();

        let dev_text = journal(&store, "2026-12-13", Kind::Dev);
        let agent_text = journal(&store, "2026-12-13", Kind::Agent);
        let line = format!(
            "\n- 17:05 · **foo** `rate-limit` · Second. [acme/foo#40]({ISSUE}) · [agent log]"
        );

        assert_eq!(dev_text.matches("[agent log]").count(), 1, "{dev_text}");
        assert!(!dev_text.contains("First."), "{dev_text}");
        assert!(dev_text.contains(&line), "{dev_text}");
        assert!(
            agent_text.contains("\n- dev entry: [17:05](2026-12-13-acme-dev.md)\n"),
            "{agent_text}"
        );
    }

    #[test]
    fn journal_dev_for_two_rounds_on_one_day_writes_two_lines() {
        let (_root, store) = store();
        let s = session(&store);

        store
            .journal_agent(&s, GITHUB, &opening(&[]), at("2026-12-13 09:31"))
            .unwrap();
        store
            .journal_dev(
                &s,
                GITHUB,
                &dev_round("Round one.", 1),
                at("2026-12-13 10:00"),
            )
            .unwrap();
        store
            .journal_dev(
                &s,
                GITHUB,
                &dev_round("Round two.", 2),
                at("2026-12-13 11:00"),
            )
            .unwrap();

        let log = "2026-12-13-acme-agent.md#foo%20·%20rate-limit%20·%20Add%20per-tenant%20rate%20limiting";

        assert_eq!(
            journal(&store, "2026-12-13", Kind::Dev),
            format!(
                "\
{DEV_HEADER_13}
- 10:00 · **foo** `rate-limit` · Round one. · [agent log]({log})
- 11:00 · **foo** `rate-limit` · Round two. · [agent log]({log})
"
            )
        );

        let agent_text = journal(&store, "2026-12-13", Kind::Agent);

        assert!(
            agent_text.contains("\n- dev entry: [11:00](2026-12-13-acme-dev.md)\n"),
            "{agent_text}"
        );
    }

    #[test]
    fn journal_dev_for_one_round_twice_on_one_day_replaces_its_line() {
        let (_root, store) = store();
        let s = session(&store);

        store
            .journal_dev(&s, GITHUB, &dev_round("First.", 1), at("2026-12-13 10:00"))
            .unwrap();
        store
            .journal_dev(&s, GITHUB, &dev_round("Second.", 1), at("2026-12-13 10:30"))
            .unwrap();

        let dev_text = journal(&store, "2026-12-13", Kind::Dev);
        let dev_key = index::dev_key(KEY, Some(1));

        assert_eq!(dev_text.matches("[agent log]").count(), 1, "{dev_text}");
        assert!(index::has(
            &raw(&store, "2026-12-13", Kind::Dev),
            Part::Dev,
            &dev_key
        ));
        assert!(!dev_text.contains("First."), "{dev_text}");
        assert!(
            dev_text.contains("\n- 10:30 · **foo** `rate-limit` · Second. · [agent log]"),
            "{dev_text}"
        );
    }

    #[test]
    fn a_line_without_a_round_and_the_round_lines_all_survive() {
        let (_root, store) = store();
        let s = session(&store);

        store
            .journal_agent(&s, GITHUB, &opening(&[]), at("2026-12-13 09:31"))
            .unwrap();

        for (update, now) in [
            (dev_round("Tenth round.", 10), "2026-12-13 10:00"),
            (dev_round("First round.", 1), "2026-12-13 11:00"),
            (dev("Whole session.", &[]), "2026-12-13 12:00"),
            (dev_round("First round, again.", 1), "2026-12-13 13:00"),
            (dev("Whole session, again.", &[]), "2026-12-13 14:00"),
        ] {
            store.journal_dev(&s, GITHUB, &update, at(now)).unwrap();
        }

        let log = "2026-12-13-acme-agent.md#foo%20·%20rate-limit%20·%20Add%20per-tenant%20rate%20limiting";

        assert_eq!(
            journal(&store, "2026-12-13", Kind::Dev),
            format!(
                "\
{DEV_HEADER_13}
- 10:00 · **foo** `rate-limit` · Tenth round. · [agent log]({log})
- 13:00 · **foo** `rate-limit` · First round, again. · [agent log]({log})
- 14:00 · **foo** `rate-limit` · Whole session, again. · [agent log]({log})
"
            )
        );
    }

    #[test]
    fn journal_dev_on_a_later_day_adds_a_new_line() {
        let (_root, store) = store();
        let s = session(&store);

        store
            .journal_agent(&s, GITHUB, &opening(&[]), at("2026-12-13 09:31"))
            .unwrap();
        store
            .journal_dev(&s, GITHUB, &dev("First.", &[]), at("2026-12-13 16:40"))
            .unwrap();

        let written = store
            .journal_dev(&s, GITHUB, &dev("Second.", &[]), at("2026-12-15 10:00"))
            .unwrap();

        assert_eq!(
            written.dev.as_deref(),
            Some("acme/_journal/2026-12/2026-12-15-acme-dev.md")
        );

        let old_day = journal(&store, "2026-12-13", Kind::Dev);
        let new_day = journal(&store, "2026-12-15", Kind::Dev);
        let agent_text = journal(&store, "2026-12-13", Kind::Agent);
        let stub_day = raw(&store, "2026-12-15", Kind::Agent);

        let new_line = "\n- 10:00 · **foo** `rate-limit` · Second. · [agent log](2026-12-13-acme-agent.md#foo%20·%20rate-limit%20·%20Add%20per-tenant%20rate%20limiting)\n";

        assert!(
            old_day.contains("\n- 16:40 · **foo** `rate-limit` · First. · "),
            "{old_day}"
        );
        assert!(new_day.ends_with(new_line), "{new_day}");
        assert!(
            agent_text.contains("\n- dev entry: [10:00](2026-12-15-acme-dev.md)\n"),
            "{agent_text}"
        );
        assert!(index::has(&stub_day, Part::Stub, KEY));
    }

    #[test]
    fn a_broken_entry_in_the_start_day_changes_nothing() {
        let (root, store) = store();
        let s = session(&store);

        store
            .journal_agent(&s, GITHUB, &opening(&[PR]), at("2026-12-13 09:31"))
            .unwrap();
        store
            .journal_dev(&s, GITHUB, &dev("Done.", &[]), at("2026-12-13 16:40"))
            .unwrap();

        let agent = path(&store, "2026-12-13", Kind::Agent);
        let broken = fs::read_to_string(&agent)
            .unwrap()
            .replace("\n\n---\n", "\n\n");
        fs::write(&agent, broken).unwrap();

        let before = snapshot(root.path());
        let more = discussion(&["More."]);

        let later = store.journal_agent(&s, GITHUB, &more, at("2027-01-04 10:00"));
        let same_day = store.journal_agent(&s, GITHUB, &more, at("2026-12-13 17:00"));
        let dev_line = store.journal_dev(&s, GITHUB, &dev("Again.", &[]), at("2026-12-13 17:00"));

        assert_eq!(code(later), "bad_journal");
        assert_eq!(code(same_day), "bad_journal");
        assert_eq!(code(dev_line), "bad_journal");
        assert_eq!(snapshot(root.path()), before);
    }

    /// Returns `text` with a frontmatter that does not parse.
    fn broken_index(text: &str) -> String {
        assert!(text.starts_with("---\njam:\n"), "{text}");

        text.replacen("jam:\n", "jam: [\n", 1)
    }

    #[test]
    fn a_broken_previous_day_is_kept_and_does_not_stop_a_new_day() {
        for kind in KINDS {
            let (_root, store) = store();
            let first = session(&store);
            let second = start(&store, "audit", "session-2", json!({}));

            store
                .journal_agent(&first, GITHUB, &opening(&[]), at("2026-12-13 09:31"))
                .unwrap();

            let previous = path(&store, "2026-12-13", kind);
            let broken = broken_index(&raw(&store, "2026-12-13", kind));
            fs::write(&previous, &broken).unwrap();

            store
                .journal_agent(&second, GITHUB, &opening(&[]), at("2026-12-14 09:00"))
                .unwrap();
            store
                .journal_dev(&second, GITHUB, &dev("Done.", &[]), at("2026-12-14 17:00"))
                .unwrap();

            assert_eq!(fs::read_to_string(previous).unwrap(), broken);
            assert!(index::has(
                &raw(&store, "2026-12-14", Kind::Agent),
                Part::Entry,
                &key(&second)
            ));
            assert!(index::has(
                &raw(&store, "2026-12-14", Kind::Dev),
                Part::Dev,
                &key(&second)
            ));

            let new_day = journal(&store, "2026-12-14", kind);
            let previous_link = format!("[← 2026-12-13](2026-12-13-acme-{}.md)", kind.suffix());

            assert!(nav(&new_day).contains(&previous_link), "{new_day}");
        }
    }

    #[test]
    fn a_previous_day_without_a_nav_line_is_kept_and_does_not_stop_a_new_day() {
        for kind in KINDS {
            let (_root, store) = store();
            let first = session(&store);
            let second = start(&store, "audit", "session-2", json!({}));

            store
                .journal_agent(&first, GITHUB, &opening(&[]), at("2026-12-13 09:31"))
                .unwrap();

            let previous = path(&store, "2026-12-13", kind);
            let text = raw(&store, "2026-12-13", kind);
            let without_nav = text.replace(&format!("\n{}\n", nav(body(&text))), "\n");
            fs::write(&previous, &without_nav).unwrap();

            store
                .journal_agent(&second, GITHUB, &opening(&[]), at("2026-12-14 09:00"))
                .unwrap();
            store
                .journal_dev(&second, GITHUB, &dev("Done.", &[]), at("2026-12-14 17:00"))
                .unwrap();

            assert_eq!(fs::read_to_string(previous).unwrap(), without_nav);
            assert!(index::has(
                &raw(&store, "2026-12-14", Kind::Agent),
                Part::Entry,
                &key(&second)
            ));
            assert!(index::has(
                &raw(&store, "2026-12-14", Kind::Dev),
                Part::Dev,
                &key(&second)
            ));

            let new_day = journal(&store, "2026-12-14", kind);
            let previous_link = format!("[← 2026-12-13](2026-12-13-acme-{}.md)", kind.suffix());

            assert!(nav(&new_day).contains(&previous_link), "{new_day}");
        }
    }

    #[test]
    fn a_broken_index_in_today_changes_nothing() {
        for kind in KINDS {
            let (root, store) = store();
            let first = session(&store);
            let second = start(&store, "audit", "session-2", json!({}));

            store
                .journal_agent(&first, GITHUB, &opening(&[]), at("2026-12-13 09:31"))
                .unwrap();
            store
                .journal_agent(&second, GITHUB, &opening(&[]), at("2026-12-14 09:00"))
                .unwrap();

            let today = path(&store, "2026-12-14", kind);
            let broken = broken_index(&raw(&store, "2026-12-14", kind));
            fs::write(today, broken).unwrap();

            let before = snapshot(root.path());
            let result =
                store.journal_dev(&first, GITHUB, &dev("Done.", &[]), at("2026-12-14 17:00"));

            assert_eq!(code(result), "bad_journal");
            assert_eq!(snapshot(root.path()), before);
        }
    }

    #[test]
    fn a_deleted_day_file_is_recreated() {
        let (_root, store) = store();
        let s = session(&store);

        let first = AgentUpdate {
            discussion: strings(&["One."]),
            ..opening(&[])
        };

        store
            .journal_agent(&s, GITHUB, &first, at("2026-12-13 09:31"))
            .unwrap();
        fs::remove_file(path(&store, "2026-12-13", Kind::Agent)).unwrap();

        store
            .journal_agent(&s, GITHUB, &discussion(&["Two."]), at("2026-12-13 10:00"))
            .unwrap();

        assert_eq!(
            journal(&store, "2026-12-13", Kind::Agent),
            format!(
                "\
{AGENT_HEADER_13}
## {HEADING}

- type: build · started 09:31

{REQUEST}

### Discussion
- One.
- Two.

---
"
            )
        );
        assert_eq!(journal(&store, "2026-12-13", Kind::Dev), DEV_HEADER_13);
    }

    #[test]
    fn sixteen_threads_write_sixteen_sessions_on_one_day() {
        const SESSIONS: usize = 16;

        let (_root, store) = store();
        let barrier = Barrier::new(SESSIONS);

        let sessions: Vec<SessionRef> = (0..SESSIONS)
            .map(|n| {
                let branch = format!("branch-{n:02}");
                let id = format!("session-{n:02}");

                start(&store, &branch, &id, json!({}))
            })
            .collect();

        thread::scope(|scope| {
            for s in &sessions {
                let store = &store;
                let barrier = &barrier;

                scope.spawn(move || {
                    let bullet = format!("{} bullet", s.session());
                    let update = discussion(&[&bullet]);

                    barrier.wait();

                    store
                        .journal_agent(s, GITHUB, &update, at("2026-12-13 09:31"))
                        .unwrap();
                });
            }
        });

        let text = raw(&store, "2026-12-13", Kind::Agent);

        assert_eq!(index::validate(&text), Ok(()));

        for s in &sessions {
            let bullet = format!("\n- {} bullet\n", s.session());

            assert!(index::has(&text, Part::Entry, &key(s)), "{text}");
            assert!(text.contains(&bullet), "{text}");
        }
    }

    #[test]
    fn two_sessions_with_one_id_on_two_branches_keep_their_blocks_and_lines() {
        let (_root, store) = store();

        let sessions = [
            start(&store, "feat-a", SESSION, json!({})),
            start(&store, "feat-b", SESSION, json!({})),
        ];

        for s in &sessions {
            let update = AgentUpdate {
                discussion: strings(&[&format!("{} first", s.branch())]),
                ..opening(&[])
            };

            store
                .journal_agent(s, GITHUB, &update, at("2026-12-13 09:31"))
                .unwrap();
        }

        for s in &sessions {
            let summary = format!("Finished {}.", s.branch());

            store
                .journal_dev(s, GITHUB, &dev(&summary, &[]), at("2026-12-13 16:40"))
                .unwrap();
        }

        for s in &sessions {
            let update = discussion(&[&format!("{} later", s.branch())]);

            store
                .journal_agent(s, GITHUB, &update, at("2026-12-15 10:00"))
                .unwrap();
        }

        let agent_text = raw(&store, "2026-12-13", Kind::Agent);
        let dev_text = raw(&store, "2026-12-13", Kind::Dev);
        let stub_day = raw(&store, "2026-12-15", Kind::Agent);

        for text in [&agent_text, &dev_text, &stub_day] {
            assert_eq!(index::validate(text), Ok(()));
        }

        assert_eq!(
            agent_text
                .matches("\n- dev entry: [16:40](2026-12-13-acme-dev.md)\n")
                .count(),
            2,
            "{agent_text}"
        );

        for s in &sessions {
            let branch = s.branch();
            let heading = format!("\n## foo · {branch} · {TITLE}\n");
            let bullets = format!("\n### Discussion\n- {branch} first\n- {branch} later\n");
            let line = format!(" · **foo** `{branch}` · Finished {branch}. · [agent log](");

            assert!(
                index::has(&agent_text, Part::Entry, &key(s)),
                "{agent_text}"
            );
            assert!(agent_text.contains(&heading), "{agent_text}");
            assert!(agent_text.contains(&bullets), "{agent_text}");
            assert!(index::has(&stub_day, Part::Stub, &key(s)), "{stub_day}");
            assert!(index::has(&dev_text, Part::Dev, &key(s)), "{dev_text}");
            assert_eq!(body(&dev_text).matches(&line).count(), 1, "{dev_text}");
        }
    }

    #[test]
    fn unknown_session_is_not_found() {
        let (_root, store) = store();
        session(&store);

        let missing = SessionRef::new(ORG, "foo", "rate-limit", "session-missing").unwrap();
        let now = at("2026-12-13 09:31");

        assert_eq!(
            code(store.journal_agent(&missing, GITHUB, &opening(&[]), now)),
            "not_found"
        );
        assert_eq!(
            code(store.journal_dev(&missing, GITHUB, &dev("Done.", &[]), now)),
            "not_found"
        );
        assert!(!store.root().join(ORG).join(JOURNAL_DIR).exists());
    }
}
