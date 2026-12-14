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

//! The frontmatter index of the journal files, and the edits of the parts it locates.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_norway::{Mapping, Value};

use crate::error::StoreError;

/// The line that closes an agent block.
pub const ENTRY_END: &str = "---";

const FENCE: &str = "---";
const YAML_END: &str = "...";
const INDEX_KEY: &str = "jam";
const ROUND_PREFIX: &str = "round-";

/// A part of a journal file that the index locates.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    /// An agent block, from its heading line through its `---` line.
    Entry,

    /// The stub line of a session in a later agent journal.
    Stub,

    /// A dev line.
    Dev,
}

impl Part {
    fn name(self) -> &'static str {
        match self {
            Part::Entry => "entry",
            Part::Stub => "stub",
            Part::Dev => "dev line",
        }
    }
}

/// The `jam` key of a journal file's frontmatter: the text of the nav line and of the first line of each part, by key.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Index {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    nav: Option<String>,

    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    entries: BTreeMap<String, String>,

    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    stubs: BTreeMap<String, String>,

    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    dev: BTreeMap<String, String>,
}

impl Index {
    fn anchors(&self, part: Part) -> &BTreeMap<String, String> {
        match part {
            Part::Entry => &self.entries,
            Part::Stub => &self.stubs,
            Part::Dev => &self.dev,
        }
    }

    fn anchors_mut(&mut self, part: Part) -> &mut BTreeMap<String, String> {
        match part {
            Part::Entry => &mut self.entries,
            Part::Stub => &mut self.stubs,
            Part::Dev => &mut self.dev,
        }
    }
}

/// A journal file: the keys of its frontmatter, its index and its body.
struct Page {
    meta: Mapping,
    index: Index,
    body: String,
}

impl Page {
    /// Returns the text of the page, with the index in its frontmatter.
    fn render(&self) -> Result<String, StoreError> {
        let index = serde_norway::to_value(&self.index).map_err(yaml_error)?;

        let mut meta = self.meta.clone();
        meta.insert(Value::from(INDEX_KEY), index);

        let yaml = serde_norway::to_string(&meta).map_err(yaml_error)?;

        Ok(format!("{FENCE}\n{yaml}{FENCE}\n{}", self.body))
    }
}

/// Returns the key of a session in its org's journal, as `{repo}/{branch}/{session}`.
pub fn session_key(repo: &str, branch: &str, session: &str) -> String {
    format!("{repo}/{branch}/{session}")
}

/// Returns the key of a dev line: the session key `key`, followed by ` round-{N}` for the line of review round `N`.
pub fn dev_key(key: &str, round: Option<u32>) -> String {
    match round {
        Some(n) => format!("{key} {ROUND_PREFIX}{n}"),
        None => key.to_string(),
    }
}

/// Returns the text of a new journal file with `body`, whose nav line is `nav`.
pub fn new_file(body: &str, nav: &str) -> Result<String, StoreError> {
    let page = Page {
        meta: Mapping::new(),
        index: Index {
            nav: Some(nav.to_string()),
            ..Index::default()
        },
        body: body.to_string(),
    };

    page.render()
}

/// Checks that the frontmatter of `text` parses, and that each indexed part found in its body is whole and found once.
pub fn validate(text: &str) -> Result<(), StoreError> {
    let page = parse(text)?;
    let lines = lines(&page.body);

    for part in [Part::Entry, Part::Stub, Part::Dev] {
        for (key, anchor) in page.index.anchors(part) {
            span(&lines, part, key, anchor)?;
        }
    }

    Ok(())
}

/// Returns whether the body of `text` holds the `part` of `key`.
pub fn has(text: &str, part: Part, key: &str) -> bool {
    let Ok(page) = parse(text) else {
        return false;
    };

    let Some(anchor) = page.index.anchors(part).get(key) else {
        return false;
    };

    matches!(span(&lines(&page.body), part, key, anchor), Ok(Some(_)))
}

/// Returns `text` with the `part` of `key` replaced by `item`, or with `item` appended, and the index updated.
/// The first line of `item` is its anchor.
pub fn upsert(text: &str, part: Part, key: &str, item: &str) -> Result<String, StoreError> {
    let mut page = parse(text)?;

    let item = item.trim_end_matches(['\r', '\n']);
    let anchor = item.lines().next().unwrap_or_default().trim_end();

    let lines = lines(&page.body);

    let found = match page.index.anchors(part).get(key) {
        Some(old) => span(&lines, part, key, old)?,
        None => None,
    };

    page.body = match found {
        Some((start, end)) => {
            let before = lines[..start].concat();
            let after = lines[end + 1..].concat();

            format!("{before}{item}\n{after}")
        }

        None => {
            if find_line(&lines, anchor)?.is_some() {
                return Err(StoreError::BadJournal(format!(
                    "The {} of {key} starts with a line the file already holds: {anchor}",
                    part.name()
                )));
            }

            let follows_a_dev_line = part == Part::Dev
                && lines
                    .last()
                    .is_some_and(|l| page.index.dev.values().any(|a| a == l.trim_end()));

            if follows_a_dev_line {
                format!("{}{item}\n", ending_with_newline(&page.body))
            } else {
                format!("{}{item}\n", after_blank_line(&page.body))
            }
        }
    };

    page.index
        .anchors_mut(part)
        .insert(key.to_string(), anchor.to_string());

    page.render()
}

/// Returns `text` with its nav line replaced by `nav`, or `bad_journal` when the index or the body has no nav line.
pub fn replace_nav(text: &str, nav: &str) -> Result<String, StoreError> {
    let mut page = parse(text)?;

    let Some(old) = page.index.nav.as_deref() else {
        return Err(StoreError::BadJournal(
            "The frontmatter has no nav line".to_string(),
        ));
    };

    let lines = lines(&page.body);

    let Some(at) = find_line(&lines, old)? else {
        return Err(StoreError::BadJournal(format!(
            "No line is the nav line: {old}"
        )));
    };

    page.body = replace_line(&lines, at, nav);
    page.index.nav = Some(nav.to_string());

    page.render()
}

/// Returns the page of `text`, or a page with no frontmatter when `text` does not start with one.
fn parse(text: &str) -> Result<Page, StoreError> {
    let Some((yaml, body)) = split(text)? else {
        return Ok(Page {
            meta: Mapping::new(),
            index: Index::default(),
            body: text.to_string(),
        });
    };

    let meta = match serde_norway::from_str(yaml) {
        Ok(Value::Mapping(meta)) => meta,
        Ok(Value::Null) => Mapping::new(),

        Ok(_) => {
            return Err(StoreError::BadJournal(
                "The frontmatter is not a YAML mapping".to_string(),
            ));
        }

        Err(e) => {
            return Err(StoreError::BadJournal(format!(
                "The frontmatter does not parse: {e}"
            )));
        }
    };

    let index = match meta.get(INDEX_KEY) {
        Some(value) => serde_norway::from_value(value.clone()).map_err(|e| {
            StoreError::BadJournal(format!(
                "The {INDEX_KEY} key of the frontmatter is wrong: {e}"
            ))
        })?,

        None => Index::default(),
    };

    Ok(Page {
        meta,
        index,
        body: body.to_string(),
    })
}

/// Returns the YAML and the body of `text` when it starts with a frontmatter.
fn split(text: &str) -> Result<Option<(&str, &str)>, StoreError> {
    let lines = lines(text);

    if lines.first().map(|l| l.trim_end()) != Some(FENCE) {
        return Ok(None);
    }

    let Some(end) = lines
        .iter()
        .skip(1)
        .position(|l| matches!(l.trim_end(), FENCE | YAML_END))
    else {
        return Err(StoreError::BadJournal(
            "The frontmatter has no closing ---".to_string(),
        ));
    };

    let yaml_start = lines[0].len();
    let yaml_end = yaml_start + lines[1..=end].concat().len();
    let body_start = yaml_end + lines[end + 1].len();

    Ok(Some((&text[yaml_start..yaml_end], &text[body_start..])))
}

/// Returns the indexes of the first and last lines of the `part` of `key` whose first line is `anchor`, or `None` when no line is `anchor`.
fn span(
    lines: &[&str],
    part: Part,
    key: &str,
    anchor: &str,
) -> Result<Option<(usize, usize)>, StoreError> {
    let Some(start) = find_line(lines, anchor)? else {
        return Ok(None);
    };

    if part != Part::Entry {
        return Ok(Some((start, start)));
    }

    let end = lines
        .iter()
        .enumerate()
        .skip(start + 1)
        .find(|(_, l)| l.trim_end() == ENTRY_END);

    match end {
        Some((end, _)) => Ok(Some((start, end))),

        None => Err(StoreError::BadJournal(format!(
            "The entry of {key} has no closing {ENTRY_END}"
        ))),
    }
}

/// Returns the index of the line of `lines` that is `anchor`, ignoring trailing whitespace, or `bad_journal` when several are.
fn find_line(lines: &[&str], anchor: &str) -> Result<Option<usize>, StoreError> {
    let mut found = lines
        .iter()
        .enumerate()
        .filter(|(_, l)| l.trim_end() == anchor)
        .map(|(i, _)| i);

    let first = found.next();

    if found.next().is_some() {
        return Err(StoreError::BadJournal(format!(
            "The line appears more than once: {anchor}"
        )));
    }

    Ok(first)
}

/// Returns the lines of `text`, each with its line ending.
fn lines(text: &str) -> Vec<&str> {
    text.split_inclusive('\n').collect()
}

/// Returns `lines` joined, with the line at `at` replaced by `line` and its line ending kept.
fn replace_line(lines: &[&str], at: usize, line: &str) -> String {
    let old = lines[at];
    let ending = &old[old.trim_end_matches(['\r', '\n']).len()..];

    let before = lines[..at].concat();
    let after = lines[at + 1..].concat();

    format!("{before}{line}{ending}{after}")
}

/// Returns `text` ending with a newline, unless it is empty.
fn ending_with_newline(text: &str) -> String {
    if text.is_empty() || text.ends_with('\n') {
        text.to_string()
    } else {
        format!("{text}\n")
    }
}

/// Returns `text` ending with a blank line, unless it is empty.
fn after_blank_line(text: &str) -> String {
    if text.is_empty() || text.ends_with("\n\n") {
        text.to_string()
    } else {
        format!("{}\n", ending_with_newline(text))
    }
}

fn yaml_error(e: serde_norway::Error) -> StoreError {
    StoreError::BadJournal(format!("The frontmatter does not serialize: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    const HEADER: &str =
        "# acme · agent journal · 2026-12-13\n\n[dev journal](2026-12-13-acme-dev.md)\n";
    const DEV_HEADER: &str =
        "# acme · dev journal · 2026-12-13\n\n[agent journal](2026-12-13-acme-agent.md)\n";
    const NAV: &str = "[dev journal](2026-12-13-acme-dev.md)";
    const DEV_NAV: &str = "[agent journal](2026-12-13-acme-agent.md)";

    fn file() -> String {
        new_file(HEADER, NAV).unwrap()
    }

    fn dev_file() -> String {
        new_file(DEV_HEADER, DEV_NAV).unwrap()
    }

    fn entry(heading: &str, body: &str) -> String {
        format!("## {heading}\n\n{body}\n\n{ENTRY_END}\n")
    }

    /// Returns the body of `text`, after its frontmatter.
    fn body(text: &str) -> String {
        parse(text).unwrap().body
    }

    fn index(text: &str) -> Index {
        parse(text).unwrap().index
    }

    fn bad_journal<T: std::fmt::Debug>(result: Result<T, StoreError>) -> String {
        match result {
            Err(StoreError::BadJournal(message)) => message,
            other => panic!("expected bad_journal, got {other:?}"),
        }
    }

    #[test]
    fn session_key_holds_the_repo_and_the_branch() {
        assert_eq!(
            session_key("foo", "feat-a", "session-1"),
            "foo/feat-a/session-1"
        );
    }

    #[test]
    fn dev_key_adds_the_round() {
        assert_eq!(dev_key("foo/b/s-1", None), "foo/b/s-1");
        assert_eq!(dev_key("foo/b/s-1", Some(3)), "foo/b/s-1 round-3");
    }

    #[test]
    fn new_file_indexes_the_nav_line() {
        let text = file();

        assert_eq!(text, format!("---\njam:\n  nav: '{NAV}'\n---\n{HEADER}"));
        assert_eq!(validate(&text), Ok(()));
    }

    #[test]
    fn upsert_appends_an_entry_after_a_blank_line_and_indexes_its_heading() {
        let one = entry("foo · a · One", "- type: build");
        let two = entry("foo · b · Two", "- type: vibe");

        let text = upsert(&file(), Part::Entry, "s-1", &one).unwrap();
        let text = upsert(&text, Part::Entry, "s-2", &two).unwrap();

        assert_eq!(body(&text), format!("{HEADER}\n{one}\n{two}"));
        assert_eq!(index(&text).entries["s-1"], "## foo · a · One");
        assert_eq!(index(&text).entries["s-2"], "## foo · b · Two");
        assert_eq!(validate(&text), Ok(()));
        assert!(has(&text, Part::Entry, "s-1"));
        assert!(!has(&text, Part::Stub, "s-1"));
    }

    #[test]
    fn upsert_replaces_only_its_entry() {
        let one = entry("foo · a · One", "- type: build");
        let two = entry("foo · b · Two", "- type: vibe");

        let text = upsert(&file(), Part::Entry, "s-1", &one).unwrap();
        let text = upsert(&text, Part::Entry, "s-2", &two).unwrap();

        let new = entry("foo · a · One", "- type: build\n\n### Discussion\n- more");
        let out = upsert(&text, Part::Entry, "s-1", &new).unwrap();

        assert_eq!(body(&out), format!("{HEADER}\n{new}\n{two}"));
    }

    #[test]
    fn text_outside_the_parts_is_kept() {
        let one = entry("foo · a · One", "- type: build");
        let two = entry("foo · b · Two", "- type: vibe");

        let before = "My notes, before.\n\n";
        let between = "\nBetween, by hand.\n  indented   \n\n";
        let after = "After, with no blank line.\nno newline at the end";

        let text = upsert(&file(), Part::Entry, "s-1", &one).unwrap();
        let text = upsert(&text, Part::Entry, "s-2", &two).unwrap();

        let mut page = parse(&text).unwrap();
        page.body = format!("{HEADER}\n{before}{one}{between}{two}{after}");
        let text = page.render().unwrap();

        let new_one = entry("foo · a · One", "- again");
        let new_two = entry("foo · b · Two", "- again");

        let out = upsert(&text, Part::Entry, "s-1", &new_one).unwrap();
        let out = upsert(&out, Part::Entry, "s-2", &new_two).unwrap();

        assert_eq!(
            body(&out),
            format!("{HEADER}\n{before}{new_one}{between}{new_two}{after}")
        );
    }

    #[test]
    fn other_frontmatter_keys_are_kept() {
        let text = format!("---\ntags:\n  - work\njam:\n  nav: \"{NAV}\"\n---\n{HEADER}");

        let out = upsert(&text, Part::Stub, "s-1", "- foo · a · One, continued").unwrap();

        assert!(out.starts_with("---\ntags:\n- work\njam:\n"), "{out}");
        assert!(has(&out, Part::Stub, "s-1"));
    }

    #[test]
    fn a_file_without_frontmatter_gets_one() {
        let out = upsert(HEADER, Part::Stub, "s-1", "- foo · a · One, continued\n").unwrap();

        assert_eq!(
            out,
            format!(
                "---\njam:\n  stubs:\n    s-1: '- foo · a · One, continued'\n---\n{HEADER}\n- foo · a · One, continued\n"
            )
        );
    }

    #[test]
    fn upsert_appends_a_new_part_when_its_anchor_line_is_gone() {
        let one = entry("foo · a · One", "- type: build");
        let text = upsert(&file(), Part::Entry, "s-1", &one).unwrap();

        let mut page = parse(&text).unwrap();
        page.body = page.body.replace("## foo · a · One", "## edited by hand");
        let text = page.render().unwrap();

        let out = upsert(&text, Part::Entry, "s-1", &one).unwrap();

        assert!(body(&out).ends_with(&format!(
            "## edited by hand\n\n- type: build\n\n---\n\n{one}"
        )));
    }

    #[test]
    fn upsert_refuses_an_anchor_line_the_file_already_holds() {
        let one = entry("foo · a · One", "- type: build");
        let text = upsert(&file(), Part::Entry, "s-1", &one).unwrap();

        let message = bad_journal(upsert(&text, Part::Entry, "s-2", &one));

        assert!(message.contains("s-2"), "{message}");
    }

    #[test]
    fn upsert_dev_line_replaces_its_line_and_keeps_the_others() {
        let text = upsert(&dev_file(), Part::Dev, "s-1", "- 09:00 · one").unwrap();
        let text = upsert(&text, Part::Dev, "s-10", "- 10:00 · ten").unwrap();

        let mut page = parse(&text).unwrap();
        page.body.push_str("- 11:00 · by hand\n");
        let text = page.render().unwrap();

        let out = upsert(&text, Part::Dev, "s-1", "- 16:40 · one again").unwrap();

        assert_eq!(
            body(&out),
            format!("{DEV_HEADER}\n- 16:40 · one again\n- 10:00 · ten\n- 11:00 · by hand\n")
        );
        assert_eq!(index(&out).dev["s-1"], "- 16:40 · one again");
    }

    #[test]
    fn upsert_dev_line_after_hand_written_text_starts_after_a_blank_line() {
        let text = upsert(&dev_file(), Part::Dev, "s-1", "- 09:00 · one").unwrap();

        let mut page = parse(&text).unwrap();
        page.body.push_str("A note.");
        let text = page.render().unwrap();

        let out = upsert(&text, Part::Dev, "s-2", "- 10:00 · two").unwrap();

        assert_eq!(
            body(&out),
            format!("{DEV_HEADER}\n- 09:00 · one\nA note.\n\n- 10:00 · two\n")
        );
    }

    #[test]
    fn upsert_dev_line_keeps_the_rounds_and_the_session_line_apart() {
        let text = upsert(
            &dev_file(),
            Part::Dev,
            &dev_key("s-1", Some(10)),
            "- 09:00 · ten",
        )
        .unwrap();
        let text = upsert(&text, Part::Dev, &dev_key("s-1", None), "- 10:00 · whole").unwrap();
        let text = upsert(&text, Part::Dev, &dev_key("s-1", Some(1)), "- 11:00 · one").unwrap();

        let text = upsert(
            &text,
            Part::Dev,
            &dev_key("s-1", Some(1)),
            "- 12:00 · one again",
        )
        .unwrap();
        let text = upsert(
            &text,
            Part::Dev,
            &dev_key("s-1", None),
            "- 13:00 · whole again",
        )
        .unwrap();

        assert_eq!(
            body(&text),
            format!("{DEV_HEADER}\n- 09:00 · ten\n- 13:00 · whole again\n- 12:00 · one again\n")
        );
    }

    #[test]
    fn replace_nav_swaps_the_nav_line_and_its_index() {
        let one = entry("foo · a · One", "- type: build");
        let text = upsert(&file(), Part::Entry, "s-1", &one).unwrap();

        let nav =
            "[dev journal](2026-12-13-acme-dev.md) · [2026-12-14 →](2026-12-14-acme-agent.md)";
        let out = replace_nav(&text, nav).unwrap();

        assert_eq!(
            body(&out),
            format!("# acme · agent journal · 2026-12-13\n\n{nav}\n\n{one}")
        );
        assert_eq!(index(&out).nav.as_deref(), Some(nav));
    }

    #[test]
    fn replace_nav_without_a_nav_line_is_bad_journal() {
        bad_journal(replace_nav(HEADER, NAV));

        let mut page = parse(&file()).unwrap();
        page.body = "# acme\n\nno nav here\n".to_string();

        bad_journal(replace_nav(&page.render().unwrap(), NAV));
    }

    #[test]
    fn validate_refuses_an_entry_without_its_closing_line() {
        let one = entry("foo · a · One", "- type: build");
        let text = upsert(&file(), Part::Entry, "s-1", &one).unwrap();

        let mut page = parse(&text).unwrap();
        page.body = page.body.replace("\n---\n", "\n");

        let message = bad_journal(validate(&page.render().unwrap()));

        assert!(message.contains("s-1"), "{message}");
    }

    #[test]
    fn validate_refuses_an_anchor_line_found_twice() {
        let text = upsert(&dev_file(), Part::Dev, "s-1", "- 09:00 · one").unwrap();

        let mut page = parse(&text).unwrap();
        page.body.push_str("- 09:00 · one\n");

        bad_journal(validate(&page.render().unwrap()));
    }

    #[test]
    fn validate_refuses_broken_frontmatter() {
        bad_journal(validate(&format!("---\njam: [\n---\n{HEADER}")));
        bad_journal(validate(&format!("---\n- a list\n---\n{HEADER}")));
        bad_journal(validate(&format!("---\njam:\n  other: x\n---\n{HEADER}")));
        bad_journal(validate(&format!("---\njam:\n  nav: x\n{HEADER}")));
    }

    #[test]
    fn validate_accepts_files_with_no_index() {
        assert_eq!(validate(HEADER), Ok(()));
        assert_eq!(validate(""), Ok(()));
        assert_eq!(validate(&format!("---\n---\n{HEADER}")), Ok(()));
        assert_eq!(validate(&format!("---\ntags: [a]\n...\n{HEADER}")), Ok(()));
    }

    #[test]
    fn a_missing_part_is_not_an_error() {
        let text = upsert(&dev_file(), Part::Dev, "s-1", "- 09:00 · one").unwrap();

        let mut page = parse(&text).unwrap();
        page.body = DEV_HEADER.to_string();
        let text = page.render().unwrap();

        assert_eq!(validate(&text), Ok(()));
        assert!(!has(&text, Part::Dev, "s-1"));
    }
}
