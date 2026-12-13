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

//! The paths, the links and the header of the journal day files.

use std::fs;
use std::path::{Path, PathBuf};

use chrono::NaiveDate;

use crate::error::StoreError;
use crate::files::{self, SESSIONS_DIR};
use crate::sessions;

pub const NAV_MARKER: &str = "<!-- jam:nav -->";

const DAY_FORMAT: &str = "%Y-%m-%d";
const MONTH_FORMAT: &str = "%Y-%m";

/// The kind of a journal file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kind {
    Agent,
    Dev,
}

impl Kind {
    pub fn suffix(self) -> &'static str {
        match self {
            Kind::Agent => "agent",
            Kind::Dev => "dev",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Kind::Agent => "agent journal",
            Kind::Dev => "dev journal",
        }
    }

    pub fn other(self) -> Kind {
        match self {
            Kind::Agent => Kind::Dev,
            Kind::Dev => Kind::Agent,
        }
    }
}

/// Returns the name of the `kind` file of `org` on `day`, such as `2026-12-13-acme-agent.md`.
pub fn file_name(org: &str, day: NaiveDate, kind: Kind) -> String {
    format!("{day}-{org}-{}.md", kind.suffix())
}

/// Returns the month folder of `day`, such as `2026-12`.
pub fn month_dir(day: NaiveDate) -> String {
    day.format(MONTH_FORMAT).to_string()
}

/// Returns the path of the `kind` file of `org` on `day` under `journal_dir`.
pub fn file_path(journal_dir: &Path, org: &str, day: NaiveDate, kind: Kind) -> PathBuf {
    journal_dir
        .join(month_dir(day))
        .join(file_name(org, day, kind))
}

/// Returns the link from a journal file of `from` to the `kind` file of `org` on `to`.
pub fn rel_link(from: NaiveDate, to: NaiveDate, org: &str, kind: Kind) -> String {
    let name = file_name(org, to, kind);
    let month = month_dir(to);

    if month_dir(from) == month {
        name
    } else {
        format!("../{month}/{name}")
    }
}

/// Returns the link fragment of `heading`, with each space as `%20`.
pub fn anchor(heading: &str) -> String {
    format!("#{}", heading.replace(' ', "%20"))
}

/// Returns the link from a journal file to `path` in the folder of the session.
pub fn session_link(repo: &str, branch: &str, session: &str, path: &str) -> String {
    format!("../../{repo}/{SESSIONS_DIR}/{branch}/{session}/{path}")
}

/// Returns the sorted days that have a `kind` file of `org` under `journal_dir`.
pub fn existing_days(
    journal_dir: &Path,
    org: &str,
    kind: Kind,
) -> Result<Vec<NaiveDate>, StoreError> {
    let mut days = Vec::new();

    for month in sessions::folders(journal_dir, None)? {
        let dir = journal_dir.join(&month);

        for entry in fs::read_dir(&dir).map_err(|e| files::io_error(&dir, e))? {
            let entry = entry.map_err(|e| files::io_error(&dir, e))?;

            let Ok(name) = entry.file_name().into_string() else {
                continue;
            };

            let Some(day) = day_of(&name, org, kind) else {
                continue;
            };

            if month_dir(day) == month && entry.path().is_file() {
                days.push(day);
            }
        }
    }

    days.sort();

    Ok(days)
}

/// Returns the header of the `kind` file of `org` on `day`: its title, a blank line and its nav line.
pub fn header(
    org: &str,
    day: NaiveDate,
    kind: Kind,
    prev: Option<NaiveDate>,
    next: Option<NaiveDate>,
) -> String {
    let nav = nav_line(org, day, kind, prev, next);

    format!("# {org} · {} · {day}\n\n{nav}\n", kind.title())
}

/// Returns the nav line of the `kind` file of `org` on `day`: links to `prev`, the other kind and `next`, then the nav marker.
pub fn nav_line(
    org: &str,
    day: NaiveDate,
    kind: Kind,
    prev: Option<NaiveDate>,
    next: Option<NaiveDate>,
) -> String {
    let mut links = Vec::new();

    if let Some(prev) = prev {
        links.push(format!("[← {prev}]({})", rel_link(day, prev, org, kind)));
    }

    let other = kind.other();
    let cross = file_name(org, day, other);
    links.push(format!("[{}]({cross})", other.title()));

    if let Some(next) = next {
        links.push(format!("[{next} →]({})", rel_link(day, next, org, kind)));
    }

    format!("{} {NAV_MARKER}", links.join(" · "))
}

/// Returns the day of the file `name` when it is a `kind` file of `org`.
fn day_of(name: &str, org: &str, kind: Kind) -> Option<NaiveDate> {
    let suffix = format!("-{org}-{}.md", kind.suffix());
    let day = NaiveDate::parse_from_str(name.strip_suffix(&suffix)?, DAY_FORMAT).ok()?;

    (file_name(org, day, kind) == name).then_some(day)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(y: i32, m: u32, d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, d).unwrap()
    }

    #[test]
    fn file_name_joins_day_org_and_kind() {
        assert_eq!(
            file_name("acme", day(2026, 12, 13), Kind::Agent),
            "2026-12-13-acme-agent.md"
        );
        assert_eq!(
            file_name("acme", day(2026, 12, 13), Kind::Dev),
            "2026-12-13-acme-dev.md"
        );
    }

    #[test]
    fn file_path_holds_the_month_folder() {
        let dir = Path::new("/f/acme/_journal");

        assert_eq!(month_dir(day(2026, 12, 13)), "2026-12");
        assert_eq!(
            file_path(dir, "acme", day(2026, 12, 13), Kind::Agent),
            dir.join("2026-12").join("2026-12-13-acme-agent.md")
        );
    }

    #[test]
    fn rel_link_in_the_same_month_is_the_file_name() {
        let link = rel_link(day(2026, 12, 13), day(2026, 12, 12), "acme", Kind::Agent);

        assert_eq!(link, "2026-12-12-acme-agent.md");
    }

    #[test]
    fn rel_link_across_months_goes_up_one_folder() {
        let link = rel_link(day(2026, 12, 1), day(2026, 11, 30), "acme", Kind::Dev);

        assert_eq!(link, "../2026-11/2026-11-30-acme-dev.md");
    }

    #[test]
    fn anchor_encodes_spaces_only() {
        assert_eq!(
            anchor("foo · rate-limit · Add x"),
            "#foo%20·%20rate-limit%20·%20Add%20x"
        );
    }

    #[test]
    fn session_link_goes_up_to_the_org_folder() {
        assert_eq!(
            session_link("foo", "rate-limit", "session-1", "round-1/report.md"),
            "../../foo/sessions/rate-limit/session-1/round-1/report.md"
        );
    }

    #[test]
    fn nav_line_lists_prev_cross_and_next() {
        let nav = nav_line(
            "acme",
            day(2026, 12, 13),
            Kind::Agent,
            Some(day(2026, 12, 12)),
            Some(day(2026, 12, 14)),
        );

        assert_eq!(
            nav,
            "[← 2026-12-12](2026-12-12-acme-agent.md) · [dev journal](2026-12-13-acme-dev.md) · [2026-12-14 →](2026-12-14-acme-agent.md) <!-- jam:nav -->"
        );
    }

    #[test]
    fn nav_line_without_prev_or_next_holds_the_cross_link() {
        let agent = nav_line("acme", day(2026, 12, 13), Kind::Agent, None, None);
        let dev = nav_line("acme", day(2026, 12, 13), Kind::Dev, None, None);

        assert_eq!(
            agent,
            "[dev journal](2026-12-13-acme-dev.md) <!-- jam:nav -->"
        );
        assert_eq!(
            dev,
            "[agent journal](2026-12-13-acme-agent.md) <!-- jam:nav -->"
        );
    }

    #[test]
    fn header_holds_the_title_and_the_nav_line() {
        let header = header(
            "acme",
            day(2026, 12, 1),
            Kind::Agent,
            Some(day(2026, 11, 30)),
            None,
        );

        assert_eq!(
            header,
            "# acme · agent journal · 2026-12-01\n\n[← 2026-11-30](../2026-11/2026-11-30-acme-agent.md) · [dev journal](2026-12-01-acme-dev.md) <!-- jam:nav -->\n"
        );
    }

    #[test]
    fn existing_days_sorts_across_months_and_skips_other_files() {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path();

        let days = [day(2026, 12, 13), day(2026, 11, 30), day(2026, 12, 1)];

        for d in days {
            let path = file_path(dir, "acme", d, Kind::Agent);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, "").unwrap();
        }

        fs::write(file_path(dir, "acme", day(2026, 12, 2), Kind::Dev), "").unwrap();
        fs::write(dir.join("2026-12").join("notes.md"), "").unwrap();
        fs::write(dir.join("2026-12").join("2026-12-13-other-agent.md"), "").unwrap();

        let found = existing_days(dir, "acme", Kind::Agent).unwrap();

        assert_eq!(
            found,
            vec![day(2026, 11, 30), day(2026, 12, 1), day(2026, 12, 13)]
        );
    }

    #[test]
    fn existing_days_of_a_missing_folder_is_empty() {
        let root = tempfile::tempdir().unwrap();

        let found = existing_days(&root.path().join("_journal"), "acme", Kind::Dev).unwrap();

        assert!(found.is_empty());
    }
}
