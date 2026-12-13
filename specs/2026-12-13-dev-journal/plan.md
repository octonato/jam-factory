# Dev Journal Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Two daily Markdown journals per org, an agent journal and a dev journal, written by the factory skills through two new `jam-factory` MCP tools.

**Architecture:** A new `journal` module in the `jam-factory-store` crate owns the paths, the Markdown format, the markers and the writes under `{root}/{org}/_journal/`. Each session keeps its block state in `journal.json` in its own folder, and the server re-renders the whole block from it on every write. The MCP exposes `journal_agent` and `journal_dev`. The skills of the four plugins call them at fixed write points.

**Tech Stack:** Rust (workspace in `app/`), `chrono`, `serde`, `percent-encoding` (already in `Cargo.lock`), `rmcp`. Skills are Markdown.

**Spec:** `factory:octonato/jam-factory/dev-journal/session-20261213-0931-ce1d6b0/spec.md`. Read it with the `read_file` tool of the `jam-factory` MCP. The spec's examples are the exact format.

## Global Constraints

- Journal files: `{root}/{org}/_journal/{YYYY-MM}/{YYYY-MM-DD}-{org}-agent.md` and `{YYYY-MM-DD}-{org}-dev.md`.
- Dates and times: local time of the machine that runs the MCP. Times show as `HH:MM`.
- Links are standard Markdown links with paths relative to the journal file. Never `[[wikilinks]]`. Heading anchors encode spaces as `%20` and nothing else.
- Markers: `<!-- jam:entry {session} -->`, `<!-- jam:stub {session} -->`, `<!-- jam:end -->`, `<!-- jam:dev {session} -->` at the end of a dev line, `<!-- jam:nav -->` at the start of the nav line.
- A block ends with a blank line, `---`, then `<!-- jam:end -->`.
- Create-issue URLs stay under 8000 bytes. A cut body ends with `…`.
- New error code: `bad_journal`. A write that meets a broken marker changes no file.
- Writes go through the existing `write_atomic` (temp file, then rename). Every journal write holds the lock file `{root}/{org}/_journal/.lock`.
- Never hold a session lock while calling `Store::update_session`: `flock` locks per open file, so a second open in the same process blocks.
- The repo's comment rules apply: a comment states what the thing is or does, in one sentence.
- Gates: `just check` and `just test` in `app/` pass after every Rust task.

## Review Focus

1. Text with newlines or a marker string in `title`, `request`, `summary` or a `discussion` bullet must not break the block. Render collapses each to one line and removes `<!--` and `-->`. Test in Task 4.
2. A journal day file deleted by hand while its session is live. The next write recreates the file, with its header and the block. Test in Task 5.
3. A `deferred.md` entry with no `- location:` line, no `**Suggested fix:**` or `issue: none`. It still renders, without the missing parts. Test in Task 3.
4. A long issue body with multi-byte characters. The cut never splits a character or a `%XX` escape. Test in Task 3.
5. `list_sessions` with a `_journal` folder in an org. It lists no extra sessions and returns no error. Test in Task 5.

---

### Task 1: Journal paths, days and the nav line

**Files:**
- Modify: `app/store/Cargo.toml` (add `percent-encoding = "2"`)
- Modify: `app/store/src/lib.rs` (add `pub mod journal;`)
- Modify: `app/store/src/error.rs` (add the `BadJournal` variant)
- Create: `app/store/src/journal/mod.rs`
- Create: `app/store/src/journal/day.rs`

**Interfaces:**
- Produces, in `error.rs`: `StoreError::BadJournal(String)` with code `"bad_journal"`, also mapped by `from_code`.
- Produces, in `journal/mod.rs`: `pub const JOURNAL_DIR: &str = "_journal";`, `pub const JOURNAL_STATE_FILE: &str = "journal.json";`, `pub const JOURNAL_DAY_FIELD: &str = "journalDay";`, `pub const JOURNAL_LOCK_FILE: &str = ".lock";`
- Produces, in `journal/day.rs`:
  - `pub enum Kind { Agent, Dev }` with `fn suffix(self) -> &'static str` (`"agent"`, `"dev"`), `fn title(self) -> &'static str` (`"agent journal"`, `"dev journal"`) and `fn other(self) -> Kind`.
  - `pub fn file_name(org: &str, day: NaiveDate, kind: Kind) -> String` → `"2026-12-13-acme-agent.md"`
  - `pub fn month_dir(day: NaiveDate) -> String` → `"2026-12"`
  - `pub fn file_path(journal_dir: &Path, org: &str, day: NaiveDate, kind: Kind) -> PathBuf`
  - `pub fn rel_link(from: NaiveDate, to: NaiveDate, org: &str, kind: Kind) -> String`: the file name in the same month, `../{YYYY-MM}/{file name}` across months.
  - `pub fn anchor(heading: &str) -> String`: `#` plus the heading with each space as `%20`.
  - `pub fn session_link(repo: &str, branch: &str, session: &str, path: &str) -> String` → `"../../{repo}/sessions/{branch}/{session}/{path}"`
  - `pub fn existing_days(journal_dir: &Path, org: &str, kind: Kind) -> Result<Vec<NaiveDate>, StoreError>`: sorted days whose file exists. A missing folder gives an empty list. Files that don't match the name pattern are skipped.
  - `pub fn header(org: &str, day: NaiveDate, kind: Kind, prev: Option<NaiveDate>, next: Option<NaiveDate>) -> String`: `# {org} · {kind title} · {day}\n\n{nav line}\n`
  - `pub fn nav_line(org: &str, day: NaiveDate, kind: Kind, prev: Option<NaiveDate>, next: Option<NaiveDate>) -> String`: `<!-- jam:nav -->`, then `[← {prev}]({link})`, `[{other kind title}]({same-day other file})` and `[{next} →]({link})`, joined by ` · `, leaving out the missing ones.

- [ ] **Step 1: Write the failing tests** in `day.rs`:
  - `file_name_joins_day_org_and_kind`: `file_name("acme", 2026-12-13, Agent) == "2026-12-13-acme-agent.md"`.
  - `rel_link_in_the_same_month_is_the_file_name` and `rel_link_across_months_goes_up_one_folder`: from 2026-12-01 to 2026-11-30 gives `"../2026-11/2026-11-30-acme-dev.md"`.
  - `anchor_encodes_spaces_only`: `anchor("foo · rate-limit · Add x") == "#foo%20·%20rate-limit%20·%20Add%20x"`.
  - `nav_line_lists_prev_cross_and_next`: exact string `<!-- jam:nav -->[← 2026-12-12](2026-12-12-acme-agent.md) · [dev journal](2026-12-13-acme-dev.md) · [2026-12-14 →](2026-12-14-acme-agent.md)`.
  - `nav_line_without_prev_or_next_holds_the_cross_link`.
  - `existing_days_sorts_across_months_and_skips_other_files`: files in `2026-11/` and `2026-12/`, plus `notes.md` and `2026-12-13-other-agent.md`. Only the matching org and kind are listed, in order.
  - In `error.rs`, extend `from_code_inverts_code` with `StoreError::BadJournal`.
- [ ] **Step 2: Run** `cargo test -p jam-factory-store journal::day` in `app/`. Expected: compile failure.
- [ ] **Step 3: Implement** the items above.
- [ ] **Step 4: Run** `cargo test -p jam-factory-store` and `just check` in `app/`. Expected: pass.

### Task 2: Markers

**Files:**
- Create: `app/store/src/journal/markers.rs`

**Interfaces:**
- Consumes: `StoreError::BadJournal`.
- Produces:
  - `pub enum BlockTag { Entry, Stub }` (`"entry"`, `"stub"`)
  - `pub fn validate(text: &str) -> Result<(), StoreError>`: every `<!-- jam:entry X -->` and `<!-- jam:stub X -->` line has a `<!-- jam:end -->` line before the next start marker or the end of the file. A stray end marker, a start marker without an end, or two blocks with the same tag and session give `BadJournal` with the session id in the message.
  - `pub fn has_block(text: &str, tag: BlockTag, session: &str) -> bool`
  - `pub fn upsert_block(text: &str, tag: BlockTag, session: &str, block: &str) -> String`: replaces the lines from the start marker to the end marker, inclusive, with `block`. Without one, appends `block` after one blank line. `block` holds its own markers and ends with `\n`.
  - `pub fn upsert_dev_line(text: &str, session: &str, line: &str) -> String`: replaces the line that ends with `<!-- jam:dev {session} -->`, or appends `line`.
  - `pub fn replace_nav(text: &str, nav: &str) -> Result<String, StoreError>`: replaces the line that starts with `<!-- jam:nav -->`. No such line gives `BadJournal`.

- [ ] **Step 1: Write the failing tests**:
  - `upsert_block_appends_after_a_blank_line`, `upsert_block_replaces_only_its_session`: two blocks; replacing the first leaves the second and the text between them byte for byte.
  - `text_outside_markers_is_kept`: hand-written lines before, between and after blocks survive a replace.
  - `validate_refuses_a_start_without_end`, `validate_refuses_a_stray_end`, `validate_refuses_a_duplicate_block`, `validate_accepts_entries_and_stubs`.
  - `upsert_dev_line_replaces_its_line_and_keeps_the_others`, `upsert_dev_line_appends_a_new_session`.
  - `replace_nav_swaps_the_nav_line`, `replace_nav_without_nav_is_bad_journal`.
- [ ] **Step 2: Run** `cargo test -p jam-factory-store journal::markers`. Expected: fail.
- [ ] **Step 3: Implement.** Work line by line. Match a marker only when it is the whole line, after trimming trailing whitespace. A dev marker matches at the end of a line.
- [ ] **Step 4: Run** `cargo test -p jam-factory-store` and `just check`. Expected: pass.

### Task 3: Deferred entries and the create-issue URL

**Files:**
- Create: `app/store/src/journal/deferred.rs`

**Interfaces:**
- Produces:
  - `#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)] pub struct Deferred { pub title: String, pub location: Option<String>, pub issue: Option<String>, pub problem: String, pub suggested_fix: Option<String> }`
  - `pub fn parse(text: &str) -> Vec<Deferred>`: one per `### E{n}: {title}` heading of the `deferred.md` format in `state.md`. `location` from `- location:`. `issue` from `- issue:` when it is not `none`. `problem` is the text after the list up to `**Suggested fix:**`, trimmed. `suggested_fix` is the text after it, trimmed. Other list lines, such as `- round:` and `- reviewed:`, are ignored.
  - `pub const MAX_URL_BYTES: usize = 8000;`
  - `pub fn issue_url(github: &str, d: &Deferred) -> String`: `https://github.com/{github}/issues/new?title={t}&body={b}`. The body is `## Problem\n\n{problem}\n\n- location: \`{location}\`\n- suggested fix: {suggested_fix}`, leaving out the missing lines. Encode with `percent_encoding::utf8_percent_encode` and `NON_ALPHANUMERIC`. When the URL is over `MAX_URL_BYTES`, cut the raw body at a char boundary and append `…`, then encode again, until it fits.

- [ ] **Step 1: Write the failing tests**:
  - `parse_reads_every_field` with a two-entry `deferred.md` copied from the `state.md` format.
  - `parse_without_location_fix_or_issue`: an entry with only a heading, `- issue: none` and a problem.
  - `issue_url_encodes_title_and_body`: title `Rate limit: 429 & retry` gives `title=Rate%20limit%3A%20429%20%26%20retry`.
  - `issue_url_cuts_a_long_body`: a problem of 20 000 `é` characters gives a URL of at most 8000 bytes that ends with `%E2%80%A6` (the encoded `…`) and decodes to valid UTF-8.
- [ ] **Step 2: Run** `cargo test -p jam-factory-store journal::deferred`. Expected: fail.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** `cargo test -p jam-factory-store` and `just check`. Expected: pass.

### Task 4: Rendering

**Files:**
- Create: `app/store/src/journal/render.rs`

**Interfaces:**
- Consumes: `day::{anchor, rel_link, session_link, Kind}`, `deferred::{Deferred, issue_url}`.
- Produces:
  - `pub fn one_line(text: &str) -> String`: joins lines with spaces, collapses runs of whitespace, removes `<!--` and `-->`, trims.
  - `pub fn heading(repo: &str, branch: &str, title: &str) -> String` → `"{repo} · {branch} · {title}"`
  - `pub fn link_label(url: &str) -> String`: `https://github.com/{o}/{n}/(pull|issues)/{k}[...]` gives `{o}/{n}#{k}`. Anything else gives the URL.
  - `pub struct AgentBlock<'a> { pub org: &'a str, pub day: NaiveDate, pub repo: &'a str, pub branch: &'a str, pub session: &'a str, pub flow: &'a str, pub github: &'a str, pub state: &'a JournalState, pub session_files: &'a [String] }`
  - `pub fn agent_block(b: &AgentBlock) -> String`: the block of the spec, from the entry marker through the end marker, ending with `\n`. Lines, in order: the heading; `- type: {flow} · started {HH:MM}`; `- session: …` (see below); `- links: …` when `state.links` is not empty; `- dev entry: [{time}]({rel link to the dev file of dev.day})` when `state.dev` is set; the request paragraph when set; `### Discussion` and its bullets when not empty; `### Deferred` and one `#### {title}` section per entry when not empty; a blank line, `---`, the end marker.
  - The `session` line: `spec` linking to `spec.md` when `session_files` holds it, else `request` linking to `request.md` when it holds that (for a `build` flow); `request` for `vibe` and `review`. Then `round {N}` per `round-{N}/report.md`, in numeric order. Left out when no file matches.
  - A deferred section: `#### {title}`, the problem, then `- location: \`{location}\`` and `- suggested fix: {fix}` when set, then `[Create issue]({issue_url})`, or `Issue: [{link_label}]({issue})` when `issue` is set.
  - `pub fn stub(org: &str, today: NaiveDate, block_day: NaiveDate, session: &str, heading: &str) -> String`: the spec's stub block, linking to `rel_link(today, block_day, org, Agent)` plus `anchor(heading)`.
  - `pub fn dev_line(org: &str, dev_day: NaiveDate, time: &str, repo: &str, branch: &str, summary: &str, links: &[String], block_day: NaiveDate, heading: &str, session: &str) -> String`: `- {time} · **{repo}** \`{branch}\` · {summary} {links joined by " · "} · [agent log]({link}) <!-- jam:dev {session} -->`, with the link list and its ` · ` left out when empty.
- `JournalState` is defined in Task 5. Define it in `journal/mod.rs` in this task so `render.rs` compiles:

```rust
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

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DevState {
    pub day: NaiveDate,
    pub time: String,
    pub summary: String,
    pub links: Vec<String>,
}
```

- [ ] **Step 1: Write the failing tests**:
  - `agent_block_matches_the_spec_example`: build the state of the spec's example (with `session_files` `["request.md", "spec.md", "round-1/report.md", "session.json"]`) and compare to the exact expected string.
  - `agent_block_leaves_out_empty_sections`: no links, no discussion, no deferred, no dev.
  - `session_line_for_a_build_without_spec_links_request`, `session_line_orders_rounds_numerically` (`round-2`, `round-10`).
  - `issued_deferred_shows_the_issue_link`.
  - `one_line_removes_newlines_and_markers`: `"a\n<!-- jam:end -->\n b"` gives `"a jam:end b"`. Render applies `one_line` to title, request, summary and each bullet.
  - `link_label_reads_prs_and_issues`.
  - `stub_and_dev_line_match_the_spec_examples`.
- [ ] **Step 2: Run** `cargo test -p jam-factory-store journal::render`. Expected: fail.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** `cargo test -p jam-factory-store` and `just check`. Expected: pass.

### Task 5: Journal writes in the store

**Files:**
- Modify: `app/store/src/journal/mod.rs`
- Modify: `app/store/src/files.rs` (make `write_atomic` `pub(crate)` if it isn't)
- Test: in `journal/mod.rs`, and `app/store/src/sessions.rs` for the `list_sessions` test

**Interfaces:**
- Consumes: Tasks 1 to 4; `Store::checked_dir`, `Store::lock`, `Store::list_files`, `Store::read_file`, `Store::update_session`, `files::{lock_file, rewrite, contained, read, write_atomic}`.
- Produces:

```rust
#[derive(Debug, Clone, Default)]
pub struct AgentUpdate {
    pub title: Option<String>,
    pub request: Option<String>,
    pub links: Vec<String>,
    pub discussion: Vec<String>,
    pub deferred: bool,
}

#[derive(Debug, Clone)]
pub struct DevUpdate {
    pub summary: String,
    pub links: Vec<String>,
}

/// The journal files a write changed, relative to the factory root.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct JournalWrite {
    pub agent: String,
    pub dev: Option<String>,
}

impl Store {
    pub fn journal_agent(&self, s: &SessionRef, github: &str, update: &AgentUpdate, now: NaiveDateTime) -> Result<JournalWrite, StoreError>;
    pub fn journal_dev(&self, s: &SessionRef, github: &str, update: &DevUpdate, now: NaiveDateTime) -> Result<JournalWrite, StoreError>;
}
```

Behaviour of both, in this order:

1. `checked_dir(s)` (gives `not_found`). Read `session.json`: `flow`, default `build`.
2. Take `lock_file({root}/{org}/_journal/.lock)`, creating `_journal` first. Check `contained(root, journal dir)`.
3. Load `journal.json` from the session folder. Without it, the state is new: `day` = today, `started` = now as `HH:MM`, `title` = `update.title` or the branch.
4. Apply the update. `title` and `request` only on a new state. `links`: add each once, in order. `discussion`: append, each through `one_line`. `deferred: true`: `deferred::parse` of `deferred.md`, or empty when it is missing. For `journal_dev`: set `dev` to today, now, the summary and the links, and also add its links to `state.links`.
5. Compute every file change in memory first: the block's day agent file; today's agent file for a stub when today ≠ `state.day`; today's dev file for `journal_dev`. A missing day file starts from `day::header`. Before creating a day, find the previous and next existing days of each kind and set its nav line. Also queue `replace_nav` on the previous day's file, to add the next link. Run `markers::validate` on every file read. On an error, return it with no file written.
6. Write each file with `write_atomic`. Write `journal.json` (pretty JSON plus `\n`) under the session lock, then drop that lock.
7. When `session.json` has no `journalDay`, call `update_session` with `{"journalDay": "{state.day}"}`.

A new day always creates both its agent and its dev file.

- [ ] **Step 1: Write the failing tests** (`now` fixed by the test; temp root; sessions made with `start_session_at` or the existing test helpers):
  - `first_write_opens_the_block_and_sets_journal_day`: files at `acme/_journal/2026-12/2026-12-13-acme-agent.md` and `…-dev.md`; `journalDay` is `2026-12-13`; `journal.json` exists.
  - `updates_append_discussion_and_add_links_once`.
  - `deferred_true_rebuilds_from_deferred_md` and `deferred_true_without_the_file_empties_it`.
  - `a_later_day_adds_one_stub_and_keeps_content_on_the_start_day`: two writes on 2026-12-15. One stub in the 12-15 agent file. The block stays in the 12-13 file and holds both updates.
  - `a_new_day_links_to_the_previous_day_and_back`: days 2026-11-30 and 2026-12-01. The 11-30 nav line gains `[2026-12-01 →](../2026-12/2026-12-01-acme-agent.md)`.
  - `journal_dev_writes_the_line_and_the_dev_entry_line`: the block's `- dev entry:` line links to the dev file.
  - `journal_dev_twice_on_one_day_replaces_the_line`, `journal_dev_on_a_later_day_adds_a_new_line`.
  - `a_broken_marker_changes_nothing`: remove the end marker of an existing block by hand. The next write fails with `bad_journal`. Every journal file and `journal.json` keep their bytes.
  - `a_deleted_day_file_is_recreated`: delete the agent file, write again, and the file holds a header and the full block.
  - `two_threads_write_two_sessions_on_one_day`: 2 sessions × 20 writes each, from 2 threads. Both blocks are present, each with 20 discussion bullets, and `markers::validate` passes.
  - `unknown_session_is_not_found`.
  - In `sessions.rs`: `list_sessions_ignores_the_journal_folder`.
- [ ] **Step 2: Run** `cargo test -p jam-factory-store journal`. Expected: fail.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** `cargo test -p jam-factory-store` and `just check`. Expected: pass.

### Task 6: MCP tools and the docs

**Files:**
- Modify: `app/mcp/src/tools.rs`
- Modify: `app/mcp/src/main.rs` only if the tool list is registered there
- Modify: `README.md`, `GLOSSARY.md`
- Modify: `claude-plugin/skills/take/state.md`, `codex-plugin/skills/take/state.md`, `gemini-plugin/skills/take/state.md`, `antigravity-plugin/skills/take/state.md`

**Interfaces:**
- Consumes: `Store::journal_agent`, `Store::journal_dev`, `AgentUpdate`, `DevUpdate`, `JournalWrite`.
- Produces: two tools.
  - `journal_agent`: args `SessionArgs` (flattened) plus optional `title: Option<String>`, `request: Option<String>`, `links: Option<Vec<String>>`, `discussion: Option<Vec<String>>`, `deferred: Option<bool>`. Description: "Opens or updates the session's block in today's agent journal under `{root}/{org}/_journal/`. `title` and `request` apply when the block opens. `links` adds GitHub issue or PR URLs once. `discussion` appends bullets. `deferred: true` rebuilds Deferred from `deferred.md`. Fails with `not_found` for an unknown session and `bad_journal` when a journal file has a broken marker."
  - `journal_dev`: args `SessionArgs` plus `summary: String` and `links: Option<Vec<String>>`. Description: "Writes the session's line in today's dev journal and links it to the session's agent block. Opens the block first when it is missing. Fails like `journal_agent`."
  - Both reply `{"agent": …, "dev": …}` from `JournalWrite`.
  - `github`: the `github` of the `repos` entry for `org/repo`. A missing entry gives `org/repo`. A config error gives `bad_config`.
  - `now`: `chrono::Local::now().naive_local()`.
  - Update the module doc of `tools.rs` to list a journal write among the tool kinds.

- [ ] **Step 1: Write the failing tests** in `tools.rs`, following `repo_config_gives_the_entry_with_defaults`:
  - `journal_agent_opens_a_block`: a configured repo with `"github": "acme/acme-foo"`. Reply paths point under `acme/_journal/`. A `deferred.md` entry gives a create link to `https://github.com/acme/acme-foo/issues/new`.
  - `journal_dev_writes_the_dev_line`.
  - `journal_agent_of_an_unknown_session_is_not_found`.
  - `journal_agent_with_a_bad_config_is_bad_config`.
- [ ] **Step 2: Run** `cargo test -p jam-factory-mcp journal`. Expected: fail.
- [ ] **Step 3: Implement the tools.**
- [ ] **Step 4: Update the docs:**
  - README: a **Dev journal** section after **Commit and archive**. It covers the layout, what each journal holds, which skills write when (the spec's write-point table), opening the factory root as an Obsidian vault, and that a failed journal write never stops a session. Add `_journal/` to the tree under **Files**. Add a row to the MCP access table: `{root}/{org}/_journal/`, read yes, write yes.
  - `state.md` in all four plugins: add both tools to the **Tools** table. Add `journal.json` to **Layout**, as "the session's journal block state; only the journal tools write it". Add `journalDay` to the `session.json` field list, as "the day of the session's agent journal block, `YYYY-MM-DD`; only the journal tools set it".
  - `GLOSSARY.md`, new `## Journal` section: **Agent journal**, **Dev journal**, **Journal block**, **Continuation stub**, each in 1 to 3 sentences, as `AGENTS.md` says.
- [ ] **Step 5: Run** `just check` and `just test` in `app/`. Expected: pass.

### Task 7: Write points in the Claude plugin skills

**Files:**
- Modify: `claude-plugin/skills/take/SKILL.md`, `claude-plugin/skills/take/vibe.md`, `claude-plugin/skills/take/triage.md`, `claude-plugin/skills/take/feedback.md`
- Modify: `claude-plugin/skills/just-vibe/SKILL.md`, `claude-plugin/skills/review/SKILL.md`, `claude-plugin/skills/feedback/SKILL.md`, `claude-plugin/skills/finalize-session/SKILL.md`

**Interfaces:**
- Consumes: the tools `journal_agent` and `journal_dev` (`mcp__plugin_jam_jam-factory__journal_agent`, `…__journal_dev`).

Add a **Journal** section to `take/SKILL.md`, and reference it from the other skills, holding these rules:
- A journal call that fails never stops the skill. Tell me the error in one line and go on.
- `title`: a short title for the session, under 60 characters. `request`: one or two sentences.
- `links`: the full GitHub URLs of the issue the session started from and of the branch's PR, when known.

Write points:
- `take/SKILL.md` **New session**, right after `request.md` is written: `journal_agent` with `title`, `request` and `links`.
- `take/SKILL.md` **Spec**, after I approve a brainstormed spec: `journal_agent` with `discussion`, one bullet per decision with its reason, at most 8.
- `take/triage.md`, after the outcome is recorded: `journal_agent` with `deferred: true`. In interactive triage, add one `discussion` bullet per finding I decided with a reason.
- `take/feedback.md` **Triage imported feedback**, after its outcome: the same call as `triage.md`.
- `take/vibe.md` and `just-vibe/SKILL.md`, right after the vibe session's `request.md` is written: `journal_agent` as in **New session**.
- `feedback/SKILL.md` and `review/SKILL.md`, where they start a vibe session: the same.
- `review/SKILL.md`, where it starts a review session: `journal_agent` with `title` `Review of {owner/name}#{pr}`, `request` from the PR title, and `links` with the PR URL.
- `review/SKILL.md`, when a review session's round reaches `done`: `journal_agent` with the `discussion` bullet `Round {N}: {count} findings` or `Round {N}: no findings`. Then `journal_dev` with the summary `Reviewed {owner/name}#{pr}, {count} findings` or `…, no findings`, and the PR URL.
- `finalize-session/SKILL.md`, between **Deferred walk** and **Archive**, only with a live session: `journal_agent` with `deferred: true`, plus one `discussion` bullet per entry we discussed in the walk. Then `journal_dev` with a one-sentence summary of what the session did, and the issue and PR URLs. Add `mcp__plugin_jam_jam-factory` tools to `allowed-tools` if they are not covered by the existing entry.

- [ ] **Step 1: Edit the skills** as listed.
- [ ] **Step 2: Check** with `grep -rn "journal_agent\|journal_dev" claude-plugin/skills`. Expected: every write point above appears once.

### Task 8: Write points in the Codex, Gemini and Antigravity plugins

**Files:**
- Modify: the same files as Task 7 under `codex-plugin/skills/`, `gemini-plugin/skills/` and `antigravity-plugin/skills/`
- Modify: `gemini-plugin/commands/finalize-session.toml` and any other `gemini-plugin/commands/*.toml` that inlines a changed skill text

**Interfaces:**
- Consumes: Task 7's text.

- [ ] **Step 1: Port** each Task 7 change into each plugin. Keep each plugin's own tool naming and wording, as the plugin's current files show. `learn` exists only in the Claude plugin, and no change touches it.
- [ ] **Step 2: Check** with `grep -rln "journal_agent" codex-plugin gemini-plugin antigravity-plugin`. Expected: the same skill files as in the Claude plugin, per plugin.
