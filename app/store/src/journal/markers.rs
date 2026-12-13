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

//! The markers of the journal files, and the edits of the blocks and lines they mark.

use std::collections::HashMap;

use crate::error::StoreError;
use crate::journal::day::NAV_MARKER;

pub const END_MARKER: &str = "<!-- jam:end -->";

const MARKER_START: &str = "<!-- jam:";
const MARKER_CLOSE: &str = " -->";
const DEV_MARKER_START: &str = "<!-- jam:dev ";
const ROUND_PREFIX: &str = "round-";

/// The kind of a journal block.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BlockTag {
    Entry,
    Stub,
}

impl BlockTag {
    pub fn name(self) -> &'static str {
        match self {
            BlockTag::Entry => "entry",
            BlockTag::Stub => "stub",
        }
    }
}

/// A marker line of a journal block.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Marker<'a> {
    Start(BlockTag, &'a str),
    End,
}

/// Returns the key of a session in the markers of its org's journal, as `{repo}/{branch}/{session}`.
pub fn session_key(repo: &str, branch: &str, session: &str) -> String {
    format!("{repo}/{branch}/{session}")
}

/// Returns the start marker of the `tag` block of `key`.
pub fn start_marker(tag: BlockTag, key: &str) -> String {
    format!("{MARKER_START}{} {key}{MARKER_CLOSE}", tag.name())
}

/// Returns the key of a dev line: the session key `key`, followed by ` round-{N}` for the line of review round `N`.
pub fn dev_key(key: &str, round: Option<u32>) -> String {
    match round {
        Some(n) => format!("{key} {ROUND_PREFIX}{n}"),
        None => key.to_string(),
    }
}

/// Returns the marker at the end of the dev line of the dev key `key`.
pub fn dev_marker(key: &str) -> String {
    format!("{DEV_MARKER_START}{key}{MARKER_CLOSE}")
}

/// Checks that each block of `text` has one end marker and that no tag and key repeats.
pub fn validate(text: &str) -> Result<(), StoreError> {
    let mut open: Option<(BlockTag, &str, usize)> = None;
    let mut last: Option<(BlockTag, &str)> = None;
    let mut seen: HashMap<(BlockTag, &str), usize> = HashMap::new();

    for (i, line) in lines(text).into_iter().enumerate() {
        let number = i + 1;

        match marker(line) {
            Some(Marker::Start(tag, key)) => {
                if let Some((tag, key, at)) = open {
                    return Err(no_end(tag, key, at));
                }

                if let Some(first) = seen.insert((tag, key), number) {
                    return Err(duplicate(tag, key, first, number));
                }

                open = Some((tag, key, number));
            }

            Some(Marker::End) => {
                let Some((tag, key, _)) = open.take() else {
                    return Err(stray_end(number, last));
                };

                last = Some((tag, key));
            }

            None => {}
        }
    }

    match open {
        Some((tag, key, at)) => Err(no_end(tag, key, at)),
        None => Ok(()),
    }
}

/// Returns whether `text` holds the `tag` block of `key`, with its end marker.
pub fn has_block(text: &str, tag: BlockTag, key: &str) -> bool {
    find(&lines(text), tag, key).is_some()
}

/// Returns `text` with the `tag` block of `key` replaced by `block`, or with `block` appended after a blank line.
pub fn upsert_block(text: &str, tag: BlockTag, key: &str, block: &str) -> String {
    let lines = lines(text);

    match find(&lines, tag, key) {
        Some((start, end)) => {
            let before = lines[..start].concat();
            let after = lines[end + 1..].concat();

            format!("{before}{block}{after}")
        }

        None => format!("{}{block}", after_blank_line(text)),
    }
}

/// Returns `text` with the dev line of the dev key `key` replaced by `line`, or with `line` appended.
/// `line` holds no line ending.
pub fn upsert_dev_line(text: &str, key: &str, line: &str) -> String {
    let lines = lines(text);

    if let Some(at) = lines.iter().position(|l| dev_key_of(l) == Some(key)) {
        return replace_line(&lines, at, line);
    }

    let follows_a_dev_line = lines.last().is_some_and(|l| dev_key_of(l).is_some());

    if follows_a_dev_line {
        format!("{}{line}\n", ending_with_newline(text))
    } else {
        format!("{}{line}\n", after_blank_line(text))
    }
}

/// Returns `text` with its nav line replaced by `nav`, or `bad_journal` when it has none.
pub fn replace_nav(text: &str, nav: &str) -> Result<String, StoreError> {
    let lines = lines(text);

    let Some(at) = lines
        .iter()
        .position(|l| l.trim_end().ends_with(NAV_MARKER))
    else {
        return Err(StoreError::BadJournal(format!(
            "No line ends with {NAV_MARKER}"
        )));
    };

    Ok(replace_line(&lines, at, nav))
}

/// Returns the lines of `text`, each with its line ending.
fn lines(text: &str) -> Vec<&str> {
    text.split_inclusive('\n').collect()
}

/// Returns the block marker that `line` holds as its whole text, ignoring trailing whitespace.
fn marker(line: &str) -> Option<Marker<'_>> {
    let line = line.trim_end();

    if line == END_MARKER {
        return Some(Marker::End);
    }

    let inner = line
        .strip_prefix(MARKER_START)?
        .strip_suffix(MARKER_CLOSE)?;
    let (tag, key) = inner.split_once(' ')?;

    let tag = match tag {
        "entry" => BlockTag::Entry,
        "stub" => BlockTag::Stub,
        _ => return None,
    };

    is_key(key).then_some(Marker::Start(tag, key))
}

/// Returns the dev key of the dev marker that `line` ends with.
fn dev_key_of(line: &str) -> Option<&str> {
    let (_, key) = line
        .trim_end()
        .strip_suffix(MARKER_CLOSE)?
        .rsplit_once(DEV_MARKER_START)?;

    is_dev_key(key).then_some(key)
}

fn is_key(text: &str) -> bool {
    !text.is_empty() && !text.contains(char::is_whitespace)
}

/// Returns whether `text` is a key, alone or followed by ` round-{N}`.
fn is_dev_key(text: &str) -> bool {
    match text.split_once(' ') {
        Some((key, round)) => is_key(key) && is_round(round),
        None => is_key(text),
    }
}

/// Returns whether `text` is `round-{N}`.
fn is_round(text: &str) -> bool {
    text.strip_prefix(ROUND_PREFIX)
        .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
}

/// Returns the indexes of the start and end lines of the `tag` block of `key`.
fn find(lines: &[&str], tag: BlockTag, key: &str) -> Option<(usize, usize)> {
    let start = lines
        .iter()
        .position(|l| marker(l) == Some(Marker::Start(tag, key)))?;

    for (i, line) in lines.iter().enumerate().skip(start + 1) {
        match marker(line) {
            Some(Marker::End) => return Some((start, i)),
            Some(Marker::Start(..)) => return None,
            None => {}
        }
    }

    None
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

fn no_end(tag: BlockTag, key: &str, at: usize) -> StoreError {
    StoreError::BadJournal(format!(
        "The {} block of {key} at line {at} has no end marker",
        tag.name()
    ))
}

fn stray_end(at: usize, last: Option<(BlockTag, &str)>) -> StoreError {
    let message = match last {
        Some((tag, key)) => format!(
            "The end marker at line {at} follows the {} block of {key}, which already ended",
            tag.name()
        ),
        None => format!("The end marker at line {at} has no block"),
    };

    StoreError::BadJournal(message)
}

fn duplicate(tag: BlockTag, key: &str, first: usize, second: usize) -> StoreError {
    StoreError::BadJournal(format!(
        "The {} block of {key} appears twice, at lines {first} and {second}",
        tag.name()
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    const HEADER: &str = "# acme · agent journal · 2026-12-13\n\n[dev journal](2026-12-13-acme-dev.md) <!-- jam:nav -->\n";
    const DEV_HEADER: &str = "# acme · dev journal · 2026-12-13\n\n[agent journal](2026-12-13-acme-agent.md) <!-- jam:nav -->\n";

    fn block(tag: BlockTag, key: &str, body: &str) -> String {
        format!("{}\n{body}\n\n---\n{END_MARKER}\n", start_marker(tag, key))
    }

    fn bad_journal(result: Result<(), StoreError>) -> String {
        match result {
            Err(StoreError::BadJournal(message)) => message,
            other => panic!("expected bad_journal, got {other:?}"),
        }
    }

    #[test]
    fn session_key_holds_the_repo_and_the_branch() {
        let a = session_key("foo", "feat-a", "session-1");
        let b = session_key("foo", "feat-b", "session-1");

        assert_eq!(a, "foo/feat-a/session-1");
        assert_eq!(
            start_marker(BlockTag::Entry, &a),
            "<!-- jam:entry foo/feat-a/session-1 -->"
        );
        assert_eq!(dev_marker(&a), "<!-- jam:dev foo/feat-a/session-1 -->");

        let text = upsert_block(
            HEADER,
            BlockTag::Entry,
            &a,
            &block(BlockTag::Entry, &a, "## a"),
        );
        let text = upsert_block(
            &text,
            BlockTag::Entry,
            &b,
            &block(BlockTag::Entry, &b, "## b"),
        );

        assert_eq!(validate(&text), Ok(()));
        assert!(has_block(&text, BlockTag::Entry, &a));
        assert!(has_block(&text, BlockTag::Entry, &b));
    }

    #[test]
    fn upsert_block_appends_after_a_blank_line() {
        let one = block(BlockTag::Entry, "s-1", "## one");
        let two = block(BlockTag::Stub, "s-2", "- two");

        let text = upsert_block(HEADER, BlockTag::Entry, "s-1", &one);
        assert_eq!(text, format!("{HEADER}\n{one}"));

        let text = upsert_block(&text, BlockTag::Stub, "s-2", &two);
        assert_eq!(text, format!("{HEADER}\n{one}\n{two}"));
    }

    #[test]
    fn upsert_block_adds_the_missing_newlines_before_the_blank_line() {
        let one = block(BlockTag::Entry, "s-1", "## one");

        assert_eq!(
            upsert_block("notes", BlockTag::Entry, "s-1", &one),
            format!("notes\n\n{one}")
        );
        assert_eq!(
            upsert_block("notes\n\n", BlockTag::Entry, "s-1", &one),
            format!("notes\n\n{one}")
        );
    }

    #[test]
    fn upsert_block_replaces_only_its_session() {
        let one = block(BlockTag::Entry, "s-1", "## one");
        let two = block(BlockTag::Entry, "s-2", "## two");
        let text = format!("{HEADER}\n{one}\n{two}");

        let new = block(BlockTag::Entry, "s-1", "## one\n\n- more");
        let out = upsert_block(&text, BlockTag::Entry, "s-1", &new);

        assert_eq!(out, format!("{HEADER}\n{new}\n{two}"));
    }

    #[test]
    fn upsert_block_matches_the_tag() {
        let entry = block(BlockTag::Entry, "s-1", "## one");
        let stub = block(BlockTag::Stub, "s-1", "- one, continued");
        let text = format!("{HEADER}\n{entry}\n{stub}");

        let new = block(BlockTag::Stub, "s-1", "- one, continued again");
        let out = upsert_block(&text, BlockTag::Stub, "s-1", &new);

        assert_eq!(out, format!("{HEADER}\n{entry}\n{new}"));
    }

    #[test]
    fn text_outside_markers_is_kept() {
        let one = block(BlockTag::Entry, "s-1", "## one");
        let two = block(BlockTag::Entry, "s-2", "## two");

        let before = "My notes, before.\n\n";
        let between = "\nBetween, by hand.\n  indented   \n\n";
        let after = "After, with no blank line.\nno newline at the end";

        let text = format!("{HEADER}\n{before}{one}{between}{two}{after}");

        let new_one = block(BlockTag::Entry, "s-1", "## one, again");
        let new_two = block(BlockTag::Entry, "s-2", "## two, again");

        let out = upsert_block(&text, BlockTag::Entry, "s-1", &new_one);
        let out = upsert_block(&out, BlockTag::Entry, "s-2", &new_two);

        assert_eq!(
            out,
            format!("{HEADER}\n{before}{new_one}{between}{new_two}{after}")
        );
    }

    #[test]
    fn a_marker_inside_a_line_is_text() {
        let one = block(BlockTag::Entry, "s-1", "## one");
        let text =
            format!("{HEADER}\nA note on {END_MARKER} markers.\n <!-- jam:entry s-2 -->\n\n{one}");

        assert_eq!(validate(&text), Ok(()));
        assert!(!has_block(&text, BlockTag::Entry, "s-2"));
    }

    #[test]
    fn markers_match_after_trimming_trailing_whitespace() {
        let text = format!("{HEADER}\n<!-- jam:entry s-1 -->  \n## one\n{END_MARKER}\t\r\n");

        let new = block(BlockTag::Entry, "s-1", "## one, again");

        assert_eq!(validate(&text), Ok(()));
        assert!(has_block(&text, BlockTag::Entry, "s-1"));
        assert_eq!(
            upsert_block(&text, BlockTag::Entry, "s-1", &new),
            format!("{HEADER}\n{new}")
        );
    }

    #[test]
    fn has_block_finds_its_tag_and_session() {
        let text = format!("{HEADER}\n{}", block(BlockTag::Entry, "s-1", "## one"));

        assert!(has_block(&text, BlockTag::Entry, "s-1"));
        assert!(!has_block(&text, BlockTag::Stub, "s-1"));
        assert!(!has_block(&text, BlockTag::Entry, "s-10"));
    }

    #[test]
    fn validate_refuses_a_start_without_end() {
        let two = block(BlockTag::Entry, "s-2", "## two");

        let before_a_start = format!("{HEADER}\n<!-- jam:entry s-1 -->\n## one\n\n{two}");
        let at_the_end = format!("{HEADER}\n{two}\n<!-- jam:stub s-3 -->\n- three\n");

        assert!(bad_journal(validate(&before_a_start)).contains("s-1"));
        assert!(bad_journal(validate(&at_the_end)).contains("s-3"));
    }

    #[test]
    fn validate_refuses_a_stray_end() {
        let one = block(BlockTag::Entry, "s-1", "## one");

        let after_a_block = format!("{HEADER}\n{one}\nnotes\n{END_MARKER}\n");
        let before_any_block = format!("{HEADER}\n{END_MARKER}\n");

        assert!(bad_journal(validate(&after_a_block)).contains("s-1"));
        bad_journal(validate(&before_any_block));
    }

    #[test]
    fn validate_refuses_a_duplicate_block() {
        let one = block(BlockTag::Entry, "s-1", "## one");
        let text = format!("{HEADER}\n{one}\n{one}");

        assert!(bad_journal(validate(&text)).contains("s-1"));
    }

    #[test]
    fn validate_accepts_entries_and_stubs() {
        let text = format!(
            "{HEADER}\n{}\n{}\n{}",
            block(BlockTag::Entry, "s-1", "## one"),
            block(BlockTag::Stub, "s-2", "- two, continued"),
            block(BlockTag::Stub, "s-1", "- one, continued"),
        );

        assert_eq!(validate(&text), Ok(()));
        assert_eq!(validate(HEADER), Ok(()));
        assert_eq!(validate(""), Ok(()));
    }

    #[test]
    fn upsert_dev_line_replaces_its_line_and_keeps_the_others() {
        let text = format!(
            "{DEV_HEADER}\n- 09:00 · one <!-- jam:dev s-1 -->\n- 10:00 · ten <!-- jam:dev s-10 -->\n- 11:00 · by hand\n"
        );

        let out = upsert_dev_line(&text, "s-1", "- 16:40 · one again <!-- jam:dev s-1 -->");

        assert_eq!(
            out,
            format!(
                "{DEV_HEADER}\n- 16:40 · one again <!-- jam:dev s-1 -->\n- 10:00 · ten <!-- jam:dev s-10 -->\n- 11:00 · by hand\n"
            )
        );
    }

    #[test]
    fn upsert_dev_line_appends_a_new_session() {
        let one = "- 09:00 · one <!-- jam:dev s-1 -->";
        let two = "- 10:00 · two <!-- jam:dev s-2 -->";

        let text = upsert_dev_line(DEV_HEADER, "s-1", one);
        assert_eq!(text, format!("{DEV_HEADER}\n{one}\n"));

        let text = upsert_dev_line(&text, "s-2", two);
        assert_eq!(text, format!("{DEV_HEADER}\n{one}\n{two}\n"));
    }

    #[test]
    fn upsert_dev_line_after_hand_written_text_starts_after_a_blank_line() {
        let one = "- 09:00 · one <!-- jam:dev s-1 -->";
        let two = "- 10:00 · two <!-- jam:dev s-2 -->";
        let text = format!("{DEV_HEADER}\n{one}\nA note.");

        let out = upsert_dev_line(&text, "s-2", two);

        assert_eq!(out, format!("{DEV_HEADER}\n{one}\nA note.\n\n{two}\n"));
    }

    #[test]
    fn dev_key_adds_the_round() {
        assert_eq!(dev_key("foo/b/s-1", None), "foo/b/s-1");
        assert_eq!(dev_key("foo/b/s-1", Some(3)), "foo/b/s-1 round-3");
        assert_eq!(
            dev_marker(&dev_key("foo/b/s-1", Some(3))),
            "<!-- jam:dev foo/b/s-1 round-3 -->"
        );
    }

    #[test]
    fn upsert_dev_line_keeps_the_rounds_and_the_session_line_apart() {
        let ten = "- 09:00 · ten <!-- jam:dev s-1 round-10 -->";
        let whole = "- 10:00 · whole <!-- jam:dev s-1 -->";
        let one = "- 11:00 · one <!-- jam:dev s-1 round-1 -->";

        let text = upsert_dev_line(DEV_HEADER, &dev_key("s-1", Some(10)), ten);
        let text = upsert_dev_line(&text, &dev_key("s-1", None), whole);
        let text = upsert_dev_line(&text, &dev_key("s-1", Some(1)), one);

        assert_eq!(text, format!("{DEV_HEADER}\n{ten}\n{whole}\n{one}\n"));

        let new_one = "- 12:00 · one again <!-- jam:dev s-1 round-1 -->";
        let new_whole = "- 13:00 · whole again <!-- jam:dev s-1 -->";

        let text = upsert_dev_line(&text, &dev_key("s-1", Some(1)), new_one);
        let text = upsert_dev_line(&text, &dev_key("s-1", None), new_whole);

        assert_eq!(
            text,
            format!("{DEV_HEADER}\n{ten}\n{new_whole}\n{new_one}\n")
        );
    }

    #[test]
    fn replace_nav_swaps_the_nav_line() {
        let one = block(BlockTag::Entry, "s-1", "## one");
        let text = format!("{HEADER}\n{one}");

        let nav = "[dev journal](2026-12-13-acme-dev.md) · [2026-12-14 →](2026-12-14-acme-agent.md) <!-- jam:nav -->";
        let out = replace_nav(&text, nav).unwrap();

        assert_eq!(
            out,
            format!("# acme · agent journal · 2026-12-13\n\n{nav}\n\n{one}")
        );
    }

    #[test]
    fn replace_nav_without_nav_is_bad_journal() {
        let text = "# acme · agent journal · 2026-12-13\n\nno nav here\n";

        let result = replace_nav(
            text,
            "[dev journal](2026-12-13-acme-dev.md) <!-- jam:nav -->",
        );

        assert!(matches!(result, Err(StoreError::BadJournal(_))));
    }
}
