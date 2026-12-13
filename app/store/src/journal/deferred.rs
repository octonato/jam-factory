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

//! The entries of a session's `deferred.md`, and the links that open them as GitHub issues.

use percent_encoding::{NON_ALPHANUMERIC, utf8_percent_encode};
use serde::{Deserialize, Serialize};

pub const MAX_URL_BYTES: usize = 8000;

const ENTRY_PREFIX: &str = "### E";
const FIELD_PREFIX: &str = "- ";
const FIX_MARKER: &str = "**Suggested fix:**";
const NO_ISSUE: &str = "none";
const ELLIPSIS: &str = "…";

/// One entry of `deferred.md`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Deferred {
    pub title: String,
    pub location: Option<String>,
    pub issue: Option<String>,
    pub problem: String,
    pub suggested_fix: Option<String>,
}

/// Returns the entries of the `deferred.md` text, in file order.
pub fn parse(text: &str) -> Vec<Deferred> {
    let mut entries = Vec::new();
    let mut lines = text.lines().peekable();

    while let Some(line) = lines.next() {
        let Some(title) = entry_title(line) else {
            continue;
        };

        let mut body = Vec::new();

        while let Some(line) = lines.next_if(|l| entry_title(l).is_none()) {
            body.push(line);
        }

        entries.push(entry(title, &body));
    }

    entries
}

/// Returns the link that opens a new issue of the `github` repo for `d`.
pub fn issue_url(github: &str, d: &Deferred) -> String {
    let title = encode(&d.title);
    let prefix = format!("https://github.com/{github}/issues/new?title={title}&body=");

    let budget = MAX_URL_BYTES.saturating_sub(prefix.len());
    let body = encode_within(&issue_body(d), budget);

    format!("{prefix}{body}")
}

/// Returns the title of the entry heading `line`, such as `### E1: {title}`.
fn entry_title(line: &str) -> Option<&str> {
    let (number, title) = line.strip_prefix(ENTRY_PREFIX)?.split_once(':')?;

    let numbered = !number.is_empty() && number.bytes().all(|b| b.is_ascii_digit());

    numbered.then(|| title.trim())
}

/// Returns the entry of `title` from the lines under its heading.
fn entry(title: &str, body: &[&str]) -> Deferred {
    let start = body.iter().take_while(|l| l.trim().is_empty()).count();
    let body = &body[start..];

    let list = body
        .iter()
        .take_while(|l| l.starts_with(FIELD_PREFIX))
        .count();
    let (fields, rest) = body.split_at(list);

    let mut location = None;
    let mut issue = None;

    for (key, value) in fields.iter().filter_map(|l| field(l)) {
        match key {
            "location" => location = Some(value.to_string()),
            "issue" if !value.eq_ignore_ascii_case(NO_ISSUE) => issue = Some(value.to_string()),
            _ => {}
        }
    }

    let fix_at = rest
        .iter()
        .position(|l| l.trim_start().starts_with(FIX_MARKER));

    let (problem, suggested_fix) = match fix_at {
        Some(at) => (&rest[..at], suggested_fix(&rest[at..])),
        None => (rest, None),
    };

    Deferred {
        title: title.to_string(),
        location,
        issue,
        problem: problem.join("\n").trim().to_string(),
        suggested_fix,
    }
}

/// Returns the key and the value of the list line `line`, such as `- location: {value}`.
fn field(line: &str) -> Option<(&str, &str)> {
    let (key, value) = line.strip_prefix(FIELD_PREFIX)?.split_once(':')?;
    let value = value.trim();

    (!value.is_empty()).then_some((key.trim(), value))
}

/// Returns the text after `**Suggested fix:**` in `lines`, which start with it.
fn suggested_fix(lines: &[&str]) -> Option<String> {
    let text = lines.join("\n");
    let fix = text.trim_start().strip_prefix(FIX_MARKER)?.trim();

    (!fix.is_empty()).then(|| fix.to_string())
}

/// Returns the body of the issue for `d`: its problem, its location and its suggested fix.
fn issue_body(d: &Deferred) -> String {
    let mut details = Vec::new();

    if let Some(location) = &d.location {
        details.push(format!("- location: `{location}`"));
    }

    if let Some(fix) = &d.suggested_fix {
        details.push(format!("- suggested fix: {fix}"));
    }

    let problem = format!("## Problem\n\n{}", d.problem);

    if details.is_empty() {
        problem
    } else {
        format!("{problem}\n\n{}", details.join("\n"))
    }
}

/// Returns `text` encoded, cut at a char and ended with `…` when its encoding is over `budget` bytes.
fn encode_within(text: &str, budget: usize) -> String {
    let encoded = encode(text);

    if encoded.len() <= budget {
        return encoded;
    }

    let room = budget.saturating_sub(encoded_len(ELLIPSIS));
    let mut used = 0;
    let mut cut = 0;

    for (at, c) in text.char_indices() {
        used += encoded_len(c.encode_utf8(&mut [0; 4]));

        if used > room {
            break;
        }

        cut = at + c.len_utf8();
    }

    encode(&format!("{}{ELLIPSIS}", &text[..cut]))
}

fn encode(text: &str) -> String {
    utf8_percent_encode(text, NON_ALPHANUMERIC).to_string()
}

fn encoded_len(text: &str) -> usize {
    utf8_percent_encode(text, NON_ALPHANUMERIC)
        .map(str::len)
        .sum()
}

#[cfg(test)]
mod tests {
    use percent_encoding::percent_decode_str;

    use super::*;

    const TWO_ENTRIES: &str = "\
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
It drifts after a clock change.

**Suggested fix:** Use a monotonic clock.
Keep the instant of the last refill.
";

    fn entry(problem: &str) -> Deferred {
        Deferred {
            title: "Rate limit: 429 & retry".to_string(),
            location: None,
            issue: None,
            problem: problem.to_string(),
            suggested_fix: None,
        }
    }

    /// Returns the decoded `body` parameter of `url`.
    fn body_of(url: &str) -> String {
        let (_, body) = url.split_once("&body=").unwrap();

        percent_decode_str(body).decode_utf8().unwrap().into_owned()
    }

    #[test]
    fn parse_reads_every_field() {
        let entries = parse(TWO_ENTRIES);

        assert_eq!(
            entries,
            vec![
                Deferred {
                    title: "Rate limit headers are missing on 429 replies".to_string(),
                    location: Some("src/limit.rs:88".to_string()),
                    issue: None,
                    problem: "Clients cannot tell when to retry.".to_string(),
                    suggested_fix: Some("Send `Retry-After` on every 429 reply.".to_string()),
                },
                Deferred {
                    title: "Token bucket refill drifts".to_string(),
                    location: Some("src/bucket.rs:12".to_string()),
                    issue: Some("https://github.com/acme/foo/issues/51".to_string()),
                    problem: "The refill uses wall-clock time.\nIt drifts after a clock change."
                        .to_string(),
                    suggested_fix: Some(
                        "Use a monotonic clock.\nKeep the instant of the last refill.".to_string()
                    ),
                },
            ]
        );
    }

    #[test]
    fn parse_without_location_fix_or_issue() {
        let text = "\
# Deferred: session-1

### E3: Logs are noisy
- issue: none

The limiter logs every request.
";

        let entries = parse(text);

        assert_eq!(
            entries,
            vec![Deferred {
                title: "Logs are noisy".to_string(),
                location: None,
                issue: None,
                problem: "The limiter logs every request.".to_string(),
                suggested_fix: None,
            }]
        );
    }

    #[test]
    fn parse_without_entries_is_empty() {
        assert!(parse("# Deferred: session-1\n").is_empty());
        assert!(parse("").is_empty());
    }

    #[test]
    fn issue_url_encodes_title_and_body() {
        let d = Deferred {
            location: Some("src/limit.rs:88".to_string()),
            suggested_fix: Some("Send it.".to_string()),
            ..entry("Clients cannot tell.")
        };

        let url = issue_url("acme/foo", &d);

        assert_eq!(
            url,
            "https://github.com/acme/foo/issues/new\
             ?title=Rate%20limit%3A%20429%20%26%20retry\
             &body=%23%23%20Problem%0A%0AClients%20cannot%20tell%2E%0A%0A\
             %2D%20location%3A%20%60src%2Flimit%2Ers%3A88%60%0A\
             %2D%20suggested%20fix%3A%20Send%20it%2E"
        );
    }

    #[test]
    fn issue_url_leaves_out_missing_lines() {
        let bare = issue_url("acme/foo", &entry("Clients cannot tell."));

        let fix_only = issue_url(
            "acme/foo",
            &Deferred {
                suggested_fix: Some("Send it.".to_string()),
                ..entry("Clients cannot tell.")
            },
        );

        assert_eq!(body_of(&bare), "## Problem\n\nClients cannot tell.");
        assert_eq!(
            body_of(&fix_only),
            "## Problem\n\nClients cannot tell.\n\n- suggested fix: Send it."
        );
    }

    #[test]
    fn issue_url_cuts_a_long_body() {
        let url = issue_url("acme/foo", &entry(&"é".repeat(20_000)));

        assert!(url.len() <= MAX_URL_BYTES);
        assert!(url.len() > MAX_URL_BYTES - "%C3%A9".len());
        assert!(url.ends_with("%E2%80%A6"));
        assert!(percent_decode_str(&url).decode_utf8().is_ok());

        let body = body_of(&url);

        assert!(body.starts_with("## Problem\n\néé"));
        assert!(body.ends_with("é…"));
    }
}
