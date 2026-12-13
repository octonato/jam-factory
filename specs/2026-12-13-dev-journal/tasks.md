# Tasks: session-20261213-0931-ce1d6b0

### T1: Journal paths, days and the nav line
- source: plan task 1
- status: done
- commit: .@ac18d78

Global constraints and review focus: see the header of `plan.md`.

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

### T2: Markers
- source: plan task 2
- status: done
- commit: .@2e9dfbd

Global constraints and review focus: see the header of `plan.md`.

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

### T3: Deferred entries and the create-issue URL
- source: plan task 3
- status: done
- commit: .@b4cf17d

Global constraints and review focus: see the header of `plan.md`.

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

### T4: Rendering
- source: plan task 4
- status: done
- commit: .@247702a

Global constraints and review focus: see the header of `plan.md`.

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
- Define `JournalState` and `DevState` in `journal/mod.rs` in this task so `render.rs` compiles:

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

### T5: Journal writes in the store
- source: plan task 5
- status: done
- commit: .@11a3a01

Global constraints and review focus: see the header of `plan.md`.

**Files:**
- Modify: `app/store/src/journal/mod.rs`
- Modify: `app/store/src/files.rs` (make `write_atomic` `pub(crate)` if it isn't)
- Test: in `journal/mod.rs`, and `app/store/src/sessions.rs` for the `list_sessions` test

**Interfaces:**
- Consumes: T1 to T4; `Store::checked_dir`, `Store::lock`, `Store::list_files`, `Store::read_file`, `Store::update_session`, `files::{lock_file, rewrite, contained, read, write_atomic}`.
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
7. When `session.json` has no `journalDay`, call `update_session` with `{"journalDay": "{state.day}"}`. Never hold a session lock while calling `update_session`.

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

### T6: MCP tools and the docs
- source: plan task 6
- status: done
- commit: .@62bba44

Global constraints and review focus: see the header of `plan.md`.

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

### T7: Write points in the Claude plugin skills
- source: plan task 7
- status: done
- commit: .@6bf589c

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

### T8: Write points in the Codex, Gemini and Antigravity plugins
- source: plan task 8
- status: done
- commit: .@f8a9248

**Files:**
- Modify: the same files as T7 under `codex-plugin/skills/`, `gemini-plugin/skills/` and `antigravity-plugin/skills/`
- Modify: `gemini-plugin/commands/finalize-session.toml` and any other `gemini-plugin/commands/*.toml` that inlines a changed skill text

**Interfaces:**
- Consumes: T7's text, as committed in `claude-plugin/skills/`.

- [ ] **Step 1: Port** each T7 change into each plugin. Keep each plugin's own tool naming and wording, as the plugin's current files show. `learn` exists only in the Claude plugin, and no change touches it.
- [ ] **Step 2: Check** with `grep -rln "journal_agent" codex-plugin gemini-plugin antigravity-plugin`. Expected: the same skill files as in the Claude plugin, per plugin.

### T9: Two sessions with the same id overwrite each other's journal block
- source: round 1 F1
- status: done
- commit: .@a59a254

The journal keys every block, stub and dev line on the bare session id (`start_marker` at `app/store/src/journal/markers.rs:52`, `dev_marker` at markers.rs:57, used at `app/store/src/journal/mod.rs:197` and mod.rs:224). Session ids are unique only inside one branch folder (`app/store/src/sessions.rs:181`, `free_name` at sessions.rs:304). All sessions of an org write to the same day file. Two sessions on two branches of one repo get the same id when they start in the same minute from the same commit; they then replace each other's block and dev line on every write. A reviewer's probe reproduced it: `start_session` for `feat-a` and `feat-b` with head `ce1d6b0` gave both `session-20261213-1059-ce1d6b0`, and the day file held only B's block.

**Suggested fix:** Put the repo and the branch in the marker key, for the entry, the stub and the dev line, so that the key is unique in the org. For example `<!-- jam:entry {repo}/{branch}/{session} -->`. Update the spec examples' marker form only in code and tests; the README and `state.md` must describe the new key if they show markers. Add a test that writes two sessions with one id on two branches and checks that both blocks and both dev lines survive.

### T10: A `#` in a session title breaks the links that point at its block
- source: round 1 F2
- status: done
- commit: .@95f619c

`anchor` encodes only spaces (`app/store/src/journal/day.rs:91`). The heading holds the session title as it is. `/jam:review` sets the title to `Review of {owner/name}#{pr}` (`claude-plugin/skills/review/SKILL.md:136`, and the same line in the codex, gemini and antigravity plugins). Every review session therefore gets a heading with a raw `#`, and its stub and `[agent log]` links end in a fragment holding a second `#`, which Obsidian reads as a heading-chain separator.

**Suggested fix:** Strip `#` and Obsidian's other reserved heading-link characters (`^ | [ ]`) from the title in `render::heading` (`app/store/src/journal/render.rs:56`), so the heading and its anchor agree. Also change the review title in the four plugins' `review/SKILL.md` to `Review of {owner/name} PR {pr}`. Add a render test with a `#` in the title.

### T11: The nav line shows its links as plain text in CommonMark viewers
- source: round 1 F3
- status: done
- commit: .@331b9ed

`nav_line` starts the line with `<!-- jam:nav -->` (`app/store/src/journal/day.rs:168`). CommonMark starts an HTML block at a line that begins with `<!--`, so the whole nav line passes through as raw HTML and its links never become links. Two reviewers confirmed with markdown-it. The dev line already puts its marker last and renders fine.

**Suggested fix:** Put the marker at the end of the nav line: `[← …](…) · [dev journal](…) <!-- jam:nav -->`. Match it with `ends_with` in `replace_nav` (`app/store/src/journal/markers.rs:145`). Update the tests that assert the nav text, and the spec-matching examples in tests. Add a test that, in a generated day file, no line starts with `<!--` except the block start, stub start and end marker lines. Reword `README.md:780` so it says the links open the files in every viewer and the jump to a block works in Obsidian (round 1 F10).

### T12: The concurrency test still passes without the journal lock
- source: round 1 F5
- status: done
- commit: .@43d1d4c

`two_threads_write_two_sessions_on_one_day` (`app/store/src/journal/mod.rs:1207`) passes with the `files::lock_file(...)` call at mod.rs:163 removed, because each write rebuilds its block from its own `journal.json` and the next write repairs a lost update.

**Suggested fix:** Give each session a single write, and run many sessions (for example 16) on as many threads, started together through a `std::sync::Barrier`, so that no later write can repair a lost update. Check that every session's block is in the file and `markers::validate` passes. Confirm by hand that the test fails with the lock removed (a few runs), then restore the lock.

### T13: The `journal_agent` description says "today's agent journal"
- source: deferred E1
- status: done
- commit: .@4f58a24

The `journal_agent` tool description (`app/mcp/src/tools.rs`, near line 589) says the tool opens or updates the block "in today's agent journal". On a later day, the tool updates the block in the agent journal of the day the session started, and adds a stub to today's file.

**Fix:** Say that the block stays in the agent journal of the day the session started, and that each later day gets a stub. Check the `journal_dev` description for the same wording. The four plugins' `skills/take/state.md` tool tables say "Opens the session's journal block in today's agent journal"; fix them the same way.

### T14: Skip the next link when the previous day's file cannot take it
- source: deferred E2, E6
- status: done
- commit: .@3346c91

`link_next` (`app/store/src/journal/mod.rs`, near line 376) reads the previous day's file with `read_journal`, which checks every block, and then calls `replace_nav` (`app/store/src/journal/markers.rs`). When that file has a broken marker, or no line that ends with the nav marker, the write fails with `bad_journal`. Every session of the org then fails to write on each new day until someone restores the file.

**Fix (decided by the user: skip):** When the previous day's file has a broken marker or no nav line, skip the next link and write the new day as usual. Do not rewrite the previous day's file in that case. A broken marker in the file the write actually changes (the start day's file, today's agent file or today's dev file) still fails with `bad_journal`. Change the existing test that shows a broken previous day stopping a later day, and add a test for a previous day with no nav line. Update the README where it describes `bad_journal`, if it mentions the previous day.

### T15: Journal rule in `take/SKILL.md` for `/jam:resume`
- source: deferred E7
- status: done
- commit: .@e172f65

`/jam:resume` reads `take/SKILL.md` with "Skip its other sections", and the **Rules** section of that file holds no journal rule. The feedback, just-vibe and review skills each have one.

**Fix:** Add a one-line rule to **Rules** in `skills/take/SKILL.md` of the four plugins (claude, codex, gemini, antigravity) that points to **Journal**, worded like the review skill's rule: "Make every journal call as **Journal** says." Adjust the path style to each plugin's file.

### T16: A resume continues the interrupted task's uncommitted work
- source: user request
- status: done
- commit: .@02c8420

`/jam:resume` sends a session at stage `implement` to **Implement** in `take/SKILL.md`. **Implement** starts with a dirty-worktree check that blocks the session on any uncommitted change. On a resume, those changes are the work of the task that was interrupted, so the block stops the very work the resume should continue. `take/vibe.md` **Implement** step 2 has the same check for vibe sessions.

**Fix**, in the four plugins (claude, codex, gemini, antigravity):

- `skills/take/SKILL.md` **Implement**: when the check finds changes, and a resume sent you here, and `tasks.md` holds a task that is not `done`, the changes are the interrupted work of the first such task. Tell me so in one line, and go on. Pass the changes to that task's implementer as work in progress: add to what step **1. Implement** passes a note that the worktree holds the interrupted run's uncommitted changes, and that it starts from them, checks them against the task, finishes what is missing and keeps what is right. In every other case, block as now.
- `skills/take/vibe.md` **Implement** step 2: the same rule for `T1`, on a resume. The work happens in the main conversation there, so it continues from the uncommitted changes itself.
- Keep the dirty-worktree block in **Verify** step 1 and in `review/SKILL.md`, since no task is open there.
- If the README describes the dirty-worktree block for `/jam:resume`, update it.

Keep each plugin's own wording and path style.

### T17: One dev line per review round
- source: deferred E5
- status: done
- commit: .@2a9a891

`upsert_dev_line` (`app/store/src/journal/markers.rs`) finds a dev line by the session key alone, so a second `journal_dev` call by the same session on the same day replaces the first line. `/jam:review` calls `journal_dev` at the end of every round, so a second review round on the same day erases the first round's line. The user decided: one dev line per review round.

**Fix:**

- `journal_dev` (store `DevUpdate` and the MCP tool args in `app/mcp/src/tools.rs`) gets an optional `round: Option<u32>`.
- With a round, the dev marker is keyed on the session key plus the round, for example `<!-- jam:dev {repo}/{branch}/{session} round-{N} -->`. Each round gets its own line. A second write for the same round on the same day replaces that round's line, so a resumed round writes it once.
- Without a round, the line keeps today's key and behaviour: one line per session per day, replaced on a second write. `/jam:finalize-session` calls it this way.
- A line with a round must never match the session's line without a round, and round 1 must never match round 10.
- The agent block's `- dev entry:` line keeps linking to the dev file of the latest `journal_dev` write.
- Tests: two rounds on one day give two lines; the same round twice on one day gives one line, with the second summary; a line without a round and a round line of the same session both survive; the existing `journal_dev_twice_on_one_day_replaces_the_line` still passes. Add an MCP test that passes `round`.
- Skills, in the four plugins: `review/SKILL.md` **Submit** step 5 passes `round` to `journal_dev`. The **Fix** path makes the same calls, so it passes `round` too. `finalize-session` passes no round.
- Docs: the `journal_dev` row of the four plugins' `skills/take/state.md` tool tables, the README **Dev journal** section and `GLOSSARY.md` (**Dev journal**) say a review round gets its own line, and every other session one line per day. Check `README.md` near line 750 and `GLOSSARY.md` near line 34.

`just` is not installed here. Run from the worktree: `cargo +1.95.0 test --manifest-path app/Cargo.toml -p jam-factory-store -p jam-factory-mcp`, `cargo +1.95.0 fmt --all --manifest-path app/Cargo.toml -- --check` and `cargo +1.95.0 clippy --manifest-path app/Cargo.toml --workspace --exclude jam-board-desktop --all-targets --locked -- -D warnings`.
