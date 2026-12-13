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

//! The Markdown of the agent blocks, the continuation stubs and the dev lines.

use chrono::NaiveDate;

use crate::journal::JournalState;
use crate::journal::day::{Kind, anchor, rel_link, session_link};
use crate::journal::deferred::{Deferred, issue_url};
use crate::journal::markers::{BlockTag, END_MARKER, dev_marker, session_key, start_marker};

const GITHUB: &str = "https://github.com/";
const BUILD_FLOW: &str = "build";
const SPEC_FILE: &str = "spec.md";
const REQUEST_FILE: &str = "request.md";
const ROUND_PREFIX: &str = "round-";
const REPORT_SUFFIX: &str = "/report.md";
const COMMENT_OPEN: &str = "<!--";
const COMMENT_CLOSE: &str = "-->";
const HEADING_RESERVED: [char; 5] = ['#', '^', '|', '[', ']'];

/// The inputs of the agent block of a session.
#[derive(Debug, Clone, Copy)]
pub struct AgentBlock<'a> {
    pub org: &'a str,
    pub day: NaiveDate,
    pub repo: &'a str,
    pub branch: &'a str,
    pub session: &'a str,
    pub flow: &'a str,
    pub github: &'a str,
    pub state: &'a JournalState,
    pub session_files: &'a [String],
}

/// Returns `text` on one trimmed line, with its whitespace collapsed and no `<!--` or `-->`.
pub fn one_line(text: &str) -> String {
    without_comments(text)
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// Returns the heading of a session's agent block, such as `foo · rate-limit · Add x`, with no `#`, `^`, `|`, `[` or `]` in the title.
pub fn heading(repo: &str, branch: &str, title: &str) -> String {
    let title = title.replace(HEADING_RESERVED, " ");

    format!("{repo} · {branch} · {}", one_line(&title))
}

/// Returns `{owner/name}#{n}` for the URL of a GitHub issue or PR, or else the URL.
pub fn link_label(url: &str) -> String {
    github_ref(url).unwrap_or_else(|| url.to_string())
}

/// Returns the agent block of a session, from its start marker through its end marker.
pub fn agent_block(b: &AgentBlock) -> String {
    let state = b.state;
    let heading = heading(b.repo, b.branch, &state.title);
    let key = session_key(b.repo, b.branch, b.session);

    let mut sections = vec![
        format!("{}\n## {heading}", start_marker(BlockTag::Entry, &key)),
        meta_lines(b).join("\n"),
    ];

    let request = state.request.as_deref().map(one_line);

    if let Some(request) = request.filter(|r| !r.is_empty()) {
        sections.push(request);
    }

    if !state.discussion.is_empty() {
        sections.push(discussion(&state.discussion));
    }

    if !state.deferred.is_empty() {
        sections.push(deferred(b.github, &state.deferred));
    }

    sections.push(format!("---\n{END_MARKER}"));

    format!("{}\n", sections.join("\n\n"))
}

/// Returns the stub block of the session `key` that links the agent journal of `today` to the block of `heading` on `block_day`.
pub fn stub(org: &str, today: NaiveDate, block_day: NaiveDate, key: &str, heading: &str) -> String {
    let link = format!(
        "{}{}",
        rel_link(today, block_day, org, Kind::Agent),
        anchor(heading)
    );

    format!(
        "{}\n- {heading}, continued → [{block_day}]({link})\n{END_MARKER}\n",
        start_marker(BlockTag::Stub, key)
    )
}

/// Returns the dev line of the dev key `key`, without a line ending.
#[allow(clippy::too_many_arguments)]
pub fn dev_line(
    org: &str,
    dev_day: NaiveDate,
    time: &str,
    repo: &str,
    branch: &str,
    summary: &str,
    links: &[String],
    block_day: NaiveDate,
    heading: &str,
    key: &str,
) -> String {
    let log = format!(
        "{}{}",
        rel_link(dev_day, block_day, org, Kind::Agent),
        anchor(heading)
    );

    let mut text = one_line(summary);

    if !links.is_empty() {
        text = format!("{text} {}", link_list(links));
    }

    format!(
        "- {time} · **{repo}** `{branch}` · {text} · [agent log]({log}) {}",
        dev_marker(key)
    )
}

/// Returns the meta lines of the block: its type, its session files, its links and its dev entry.
fn meta_lines(b: &AgentBlock) -> Vec<String> {
    let state = b.state;
    let mut lines = vec![format!("- type: {} · started {}", b.flow, state.started)];

    if let Some(line) = session_line(b) {
        lines.push(line);
    }

    if !state.links.is_empty() {
        lines.push(format!("- links: {}", link_list(&state.links)));
    }

    if let Some(dev) = &state.dev {
        let link = rel_link(b.day, dev.day, b.org, Kind::Dev);
        lines.push(format!("- dev entry: [{}]({link})", dev.time));
    }

    lines
}

/// Returns the `session` line, linking to the spec or the request and to each round report.
fn session_line(b: &AgentBlock) -> Option<String> {
    let mut targets: Vec<(String, &str)> = Vec::new();

    if let Some((label, path)) = first_file(b) {
        targets.push((label.to_string(), path));
    }

    let mut rounds: Vec<(u64, &str)> = b
        .session_files
        .iter()
        .filter_map(|f| Some((round_number(f)?, f.as_str())))
        .collect();
    rounds.sort();

    for (n, path) in rounds {
        targets.push((format!("round {n}"), path));
    }

    if targets.is_empty() {
        return None;
    }

    let links: Vec<String> = targets
        .iter()
        .map(|(label, path)| {
            let link = session_link(b.repo, b.branch, b.session, path);
            format!("[{label}]({link})")
        })
        .collect();

    Some(format!("- session: {}", links.join(" · ")))
}

/// Returns the label and the path of the spec or the request that the `session` line starts with.
fn first_file(b: &AgentBlock) -> Option<(&'static str, &'static str)> {
    let has = |name: &str| b.session_files.iter().any(|f| f == name);

    if b.flow == BUILD_FLOW && has(SPEC_FILE) {
        Some(("spec", SPEC_FILE))
    } else if has(REQUEST_FILE) {
        Some(("request", REQUEST_FILE))
    } else {
        None
    }
}

/// Returns `N` when `path` is the round report `round-{N}/report.md`.
fn round_number(path: &str) -> Option<u64> {
    let number = path
        .strip_prefix(ROUND_PREFIX)?
        .strip_suffix(REPORT_SUFFIX)?;

    if !number.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }

    number.parse().ok()
}

/// Returns the Discussion section with one bullet per entry of `bullets`.
fn discussion(bullets: &[String]) -> String {
    let mut lines = vec!["### Discussion".to_string()];
    lines.extend(bullets.iter().map(|b| format!("- {}", one_line(b))));

    lines.join("\n")
}

/// Returns the Deferred section with one `####` section per entry.
fn deferred(github: &str, entries: &[Deferred]) -> String {
    let sections: Vec<String> = entries.iter().map(|d| deferred_entry(github, d)).collect();

    format!("### Deferred\n{}", sections.join("\n\n"))
}

/// Returns the section of `d`: its title, its problem, its location and fix, and its issue link.
fn deferred_entry(github: &str, d: &Deferred) -> String {
    let mut head = format!("#### {}", one_line(&d.title));
    let problem = without_comments(&d.problem);

    if !problem.trim().is_empty() {
        head = format!("{head}\n{}", problem.trim());
    }

    let mut details = Vec::new();

    if let Some(location) = &d.location {
        details.push(format!("- location: `{}`", one_line(location)));
    }

    if let Some(fix) = &d.suggested_fix {
        details.push(format!("- suggested fix: {}", one_line(fix)));
    }

    let issue = match &d.issue {
        Some(issue) => format!("Issue: {}", link(issue)),
        None => format!("[Create issue]({})", issue_url(github, d)),
    };

    let mut parts = vec![head];

    if !details.is_empty() {
        parts.push(details.join("\n"));
    }

    parts.push(issue);

    parts.join("\n\n")
}

/// Returns the links to `urls`, joined by ` · `.
fn link_list(urls: &[String]) -> String {
    urls.iter().map(|u| link(u)).collect::<Vec<_>>().join(" · ")
}

/// Returns the Markdown link to `url`, with the label of `link_label`.
fn link(url: &str) -> String {
    let url = one_line(url);

    format!("[{}]({url})", link_label(&url))
}

/// Returns `{owner/name}#{n}` when `url` is the URL of a GitHub issue or PR.
fn github_ref(url: &str) -> Option<String> {
    let mut parts = url.strip_prefix(GITHUB)?.splitn(4, '/');

    let owner = parts.next()?;
    let name = parts.next()?;
    let kind = parts.next()?;
    let number = parts.next()?.split(['/', '#', '?']).next()?;

    let valid = !owner.is_empty()
        && !name.is_empty()
        && matches!(kind, "pull" | "issues")
        && !number.is_empty()
        && number.bytes().all(|b| b.is_ascii_digit());

    valid.then(|| format!("{owner}/{name}#{number}"))
}

/// Returns `text` without `<!--` and `-->`.
fn without_comments(text: &str) -> String {
    let mut text = text.to_string();

    while text.contains(COMMENT_OPEN) || text.contains(COMMENT_CLOSE) {
        text = text.replace(COMMENT_OPEN, "").replace(COMMENT_CLOSE, "");
    }

    text
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::journal::DevState;
    use crate::journal::markers;

    const SESSION: &str = "session-20261213-0931-ce1d6b0";
    const KEY: &str = "foo/rate-limit/session-20261213-0931-ce1d6b0";
    const PR: &str = "https://github.com/acme/foo/pull/42";
    const ISSUE: &str = "https://github.com/acme/foo/issues/40";
    const HEADING: &str = "foo · rate-limit · Add per-tenant rate limiting";

    fn day(y: i32, m: u32, d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, d).unwrap()
    }

    fn files(names: &[&str]) -> Vec<String> {
        names.iter().map(|n| n.to_string()).collect()
    }

    fn missing_headers() -> Deferred {
        Deferred {
            title: "Rate limit headers are missing on 429 replies".to_string(),
            location: Some("src/limit.rs:88".to_string()),
            issue: None,
            problem: "Clients cannot tell when to retry.".to_string(),
            suggested_fix: Some("Send `Retry-After` on every 429 reply.".to_string()),
        }
    }

    /// Returns the state of the block of the spec's example.
    fn spec_state() -> JournalState {
        JournalState {
            day: day(2026, 12, 13),
            started: "09:31".to_string(),
            title: "Add per-tenant rate limiting".to_string(),
            request: Some("Add a per-tenant rate limit to the public API.".to_string()),
            links: files(&[PR, ISSUE]),
            discussion: files(&["We picked a token bucket per tenant over a global limiter."]),
            deferred: vec![missing_headers()],
            dev: Some(DevState {
                day: day(2026, 12, 13),
                time: "16:40".to_string(),
                summary: "Added per-tenant rate limiting.".to_string(),
                links: files(&[PR]),
            }),
        }
    }

    /// Returns a state with a title and a start time only.
    fn bare_state() -> JournalState {
        JournalState {
            day: day(2026, 12, 13),
            started: "09:31".to_string(),
            title: "Add per-tenant rate limiting".to_string(),
            ..JournalState::default()
        }
    }

    fn render(state: &JournalState, flow: &str, session_files: &[String]) -> String {
        agent_block(&AgentBlock {
            org: "acme",
            day: day(2026, 12, 13),
            repo: "foo",
            branch: "rate-limit",
            session: SESSION,
            flow,
            github: "acme/foo",
            state,
            session_files,
        })
    }

    fn session_line(block: &str) -> Option<&str> {
        block.lines().find(|l| l.starts_with("- session: "))
    }

    fn link(path: &str) -> String {
        format!("../../foo/sessions/rate-limit/{SESSION}/{path}")
    }

    #[test]
    fn agent_block_matches_the_spec_example() {
        let session_files = files(&["request.md", "spec.md", "round-1/report.md", "session.json"]);

        let block = render(&spec_state(), "build", &session_files);

        let url = issue_url("acme/foo", &missing_headers());
        let expected = format!(
            "\
<!-- jam:entry foo/rate-limit/session-20261213-0931-ce1d6b0 -->
## foo · rate-limit · Add per-tenant rate limiting

- type: build · started 09:31
- session: [spec](../../foo/sessions/rate-limit/session-20261213-0931-ce1d6b0/spec.md) · [round 1](../../foo/sessions/rate-limit/session-20261213-0931-ce1d6b0/round-1/report.md)
- links: [acme/foo#42](https://github.com/acme/foo/pull/42) · [acme/foo#40](https://github.com/acme/foo/issues/40)
- dev entry: [16:40](2026-12-13-acme-dev.md)

Add a per-tenant rate limit to the public API.

### Discussion
- We picked a token bucket per tenant over a global limiter.

### Deferred
#### Rate limit headers are missing on 429 replies
Clients cannot tell when to retry.

- location: `src/limit.rs:88`
- suggested fix: Send `Retry-After` on every 429 reply.

[Create issue]({url})

---
<!-- jam:end -->
"
        );

        assert_eq!(block, expected);
    }

    #[test]
    fn agent_block_leaves_out_empty_sections() {
        let state = JournalState {
            request: Some("Add a per-tenant rate limit to the public API.".to_string()),
            ..bare_state()
        };

        let with_request = render(&state, "build", &files(&["spec.md"]));
        let bare = render(&bare_state(), "vibe", &[]);

        assert_eq!(
            with_request,
            format!(
                "\
<!-- jam:entry {KEY} -->
## {HEADING}

- type: build · started 09:31
- session: [spec]({})

Add a per-tenant rate limit to the public API.

---
<!-- jam:end -->
",
                link("spec.md")
            )
        );

        assert_eq!(
            bare,
            format!(
                "\
<!-- jam:entry {KEY} -->
## {HEADING}

- type: vibe · started 09:31

---
<!-- jam:end -->
"
            )
        );
    }

    #[test]
    fn session_line_for_a_build_without_spec_links_request() {
        let block = render(
            &bare_state(),
            "build",
            &files(&["request.md", "session.json"]),
        );

        assert_eq!(
            session_line(&block),
            Some(format!("- session: [request]({})", link("request.md")).as_str())
        );
    }

    #[test]
    fn session_line_of_a_vibe_or_review_links_request() {
        let session_files = files(&["request.md", "spec.md"]);
        let expected = format!("- session: [request]({})", link("request.md"));

        for flow in ["vibe", "review"] {
            let block = render(&bare_state(), flow, &session_files);

            assert_eq!(session_line(&block), Some(expected.as_str()));
        }
    }

    #[test]
    fn session_line_orders_rounds_numerically() {
        let session_files = files(&[
            "request.md",
            "round-10/report.md",
            "round-2/findings.md",
            "round-2/report.md",
            "round-x/report.md",
            "spec.md",
        ]);

        let block = render(&bare_state(), "build", &session_files);

        assert_eq!(
            session_line(&block),
            Some(
                format!(
                    "- session: [spec]({}) · [round 2]({}) · [round 10]({})",
                    link("spec.md"),
                    link("round-2/report.md"),
                    link("round-10/report.md")
                )
                .as_str()
            )
        );
    }

    #[test]
    fn issued_deferred_shows_the_issue_link() {
        let state = JournalState {
            deferred: vec![Deferred {
                title: "Token bucket refill drifts".to_string(),
                location: None,
                issue: Some("https://github.com/acme/foo/issues/51".to_string()),
                problem: "The refill uses wall-clock time.".to_string(),
                suggested_fix: None,
            }],
            ..bare_state()
        };

        let block = render(&state, "build", &[]);

        assert!(block.ends_with(
            "\
### Deferred
#### Token bucket refill drifts
The refill uses wall-clock time.

Issue: [acme/foo#51](https://github.com/acme/foo/issues/51)

---
<!-- jam:end -->
"
        ));
        assert!(!block.contains("Create issue"));
    }

    #[test]
    fn deferred_entries_are_separated_by_a_blank_line() {
        let state = JournalState {
            deferred: vec![
                Deferred {
                    issue: Some(ISSUE.to_string()),
                    ..missing_headers()
                },
                Deferred {
                    title: "Logs are noisy".to_string(),
                    location: None,
                    issue: Some(PR.to_string()),
                    problem: "The limiter logs every request.".to_string(),
                    suggested_fix: None,
                },
            ],
            ..bare_state()
        };

        let block = render(&state, "build", &[]);

        assert!(block.contains(
            "\
- suggested fix: Send `Retry-After` on every 429 reply.

Issue: [acme/foo#40](https://github.com/acme/foo/issues/40)

#### Logs are noisy
The limiter logs every request.

Issue: [acme/foo#42](https://github.com/acme/foo/pull/42)
"
        ));
    }

    #[test]
    fn one_line_removes_newlines_and_markers() {
        assert_eq!(one_line("a\n<!-- jam:end -->\n b"), "a jam:end b");
        assert_eq!(one_line("  a \t\r\n\n b  "), "a b");
        assert_eq!(one_line("<!<!---- x"), "x");
        assert_eq!(one_line("x <!-- y"), "x y");
    }

    #[test]
    fn agent_block_keeps_markers_out_of_its_text() {
        let state = JournalState {
            title: "Add\n<!-- jam:end -->\nlimits".to_string(),
            request: Some("One.\n\n<!-- jam:entry s-2 -->\nTwo.".to_string()),
            discussion: files(&["First\nsecond", "<!-- jam:stub s-3 -->"]),
            deferred: vec![Deferred {
                title: "Bad -->".to_string(),
                location: Some("src/a.rs\n<!-- jam:end -->".to_string()),
                issue: None,
                problem: "Line one.\n<!-- jam:end -->\nLine two.".to_string(),
                suggested_fix: Some("Fix\n<!-- jam:end -->".to_string()),
            }],
            ..bare_state()
        };

        let block = render(&state, "build", &[]);

        assert_eq!(markers::validate(&block), Ok(()));
        assert!(markers::has_block(&block, BlockTag::Entry, KEY));
        assert_eq!(block.matches("<!--").count(), 2);
        assert_eq!(block.matches("-->").count(), 2);

        assert!(block.contains("\n## foo · rate-limit · Add jam:end limits\n"));
        assert!(block.contains("\n\nOne. jam:entry s-2 Two.\n\n"));
        assert!(block.contains("\n- First second\n- jam:stub s-3\n"));
        assert!(block.contains("\n#### Bad\nLine one.\n jam:end \nLine two.\n"));
        assert!(block.contains("\n- location: `src/a.rs jam:end`\n- suggested fix: Fix jam:end\n"));
    }

    #[test]
    fn heading_collapses_the_title() {
        assert_eq!(
            heading("foo", "rate-limit", "Add per-tenant\nrate limiting"),
            HEADING
        );
    }

    #[test]
    fn heading_and_anchor_drop_the_reserved_characters_of_the_title() {
        let state = JournalState {
            title: "Review of acme/foo#42 [WIP] ^a | b".to_string(),
            ..bare_state()
        };

        let heading = heading("foo", "rate-limit", &state.title);
        let anchor = "#foo%20·%20rate-limit%20·%20Review%20of%20acme/foo%2042%20WIP%20a%20b";

        let block = render(&state, "review", &[]);
        let stub = stub("acme", day(2026, 12, 14), day(2026, 12, 13), KEY, &heading);

        let line = dev_line(
            "acme",
            day(2026, 12, 13),
            "16:40",
            "foo",
            "rate-limit",
            "Reviewed acme/foo#42, no findings",
            &[],
            day(2026, 12, 13),
            &heading,
            KEY,
        );

        assert_eq!(heading, "foo · rate-limit · Review of acme/foo 42 WIP a b");
        assert!(block.contains(&format!("\n## {heading}\n")));
        assert!(stub.contains(&format!(
            ", continued → [2026-12-13](2026-12-13-acme-agent.md{anchor})\n"
        )));
        assert!(line.contains(&format!(
            " · [agent log](2026-12-13-acme-agent.md{anchor}) "
        )));
    }

    #[test]
    fn link_label_reads_prs_and_issues() {
        assert_eq!(link_label(PR), "acme/foo#42");
        assert_eq!(link_label(ISSUE), "acme/foo#40");
        assert_eq!(
            link_label("https://github.com/acme/foo/pull/42/files"),
            "acme/foo#42"
        );
        assert_eq!(
            link_label("https://github.com/acme/foo/issues/40#issuecomment-1"),
            "acme/foo#40"
        );

        for other in [
            "https://github.com/acme/foo/commit/abc123",
            "https://github.com/acme/foo/pull/",
            "https://github.com/acme/foo/pull/4x2",
            "https://github.com/acme/foo",
            "https://example.com/acme/foo/pull/42",
            "not a url",
        ] {
            assert_eq!(link_label(other), other);
        }
    }

    #[test]
    fn stub_and_dev_line_match_the_spec_examples() {
        let stub = stub("acme", day(2027, 1, 4), day(2026, 12, 13), KEY, HEADING);

        let line = dev_line(
            "acme",
            day(2026, 12, 13),
            "16:40",
            "foo",
            "rate-limit",
            "Added per-tenant rate limiting.",
            &files(&[PR]),
            day(2026, 12, 13),
            HEADING,
            KEY,
        );

        assert_eq!(
            stub,
            "\
<!-- jam:stub foo/rate-limit/session-20261213-0931-ce1d6b0 -->
- foo · rate-limit · Add per-tenant rate limiting, continued → [2026-12-13](../2026-12/2026-12-13-acme-agent.md#foo%20·%20rate-limit%20·%20Add%20per-tenant%20rate%20limiting)
<!-- jam:end -->
"
        );

        assert_eq!(
            line,
            "- 16:40 · **foo** `rate-limit` · Added per-tenant rate limiting. [acme/foo#42](https://github.com/acme/foo/pull/42) · [agent log](2026-12-13-acme-agent.md#foo%20·%20rate-limit%20·%20Add%20per-tenant%20rate%20limiting) <!-- jam:dev foo/rate-limit/session-20261213-0931-ce1d6b0 -->"
        );
    }

    #[test]
    fn dev_line_without_links_leaves_out_the_list() {
        let line = dev_line(
            "acme",
            day(2026, 12, 13),
            "16:40",
            "foo",
            "rate-limit",
            "Added per-tenant rate limiting.",
            &[],
            day(2026, 12, 13),
            HEADING,
            KEY,
        );

        assert_eq!(
            line,
            "- 16:40 · **foo** `rate-limit` · Added per-tenant rate limiting. · [agent log](2026-12-13-acme-agent.md#foo%20·%20rate-limit%20·%20Add%20per-tenant%20rate%20limiting) <!-- jam:dev foo/rate-limit/session-20261213-0931-ce1d6b0 -->"
        );
    }

    #[test]
    fn dev_line_keeps_markers_out_of_the_summary() {
        let line = dev_line(
            "acme",
            day(2027, 1, 4),
            "08:05",
            "foo",
            "rate-limit",
            "Done.\n<!-- jam:dev s-2 -->",
            &[],
            day(2026, 12, 13),
            HEADING,
            KEY,
        );

        assert!(!line.contains('\n'));
        assert!(
            line.contains(
                " · Done. jam:dev s-2 · [agent log](../2026-12/2026-12-13-acme-agent.md#"
            )
        );
        assert!(line.ends_with(&format!(") {}", dev_marker(KEY))));
        assert_eq!(line.matches("<!--").count(), 1);
        assert!(!line.contains(END_MARKER));
    }
}
