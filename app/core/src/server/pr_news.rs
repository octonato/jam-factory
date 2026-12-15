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

//! Keeps the seen and the new pull request numbers of each main checkout.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

use serde::{Deserialize, Serialize};

use super::prs::Pr;

/// The new pull requests of the main checkout `repo`.
#[derive(Debug, PartialEq, Serialize)]
pub struct NewPrs {
    pub repo: String,
    pub numbers: Vec<u64>,
}

/// The seen and the new pull request numbers of one main checkout.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
struct Record {
    seen: BTreeSet<u64>,
    new: BTreeSet<u64>,
}

/// The content of the PR news file.
#[derive(Serialize, Deserialize)]
struct File {
    repos: BTreeMap<String, Record>,
}

/// The seen and the new pull request numbers of each main checkout, by its path, kept in `file` or in memory only without one.
#[derive(Default)]
pub struct PrNews {
    file: Option<PathBuf>,
    repos: Mutex<BTreeMap<String, Record>>,
}

impl PrNews {
    /// The record in `file`, or an empty one when it is `None`, missing, unreadable or invalid.
    pub fn load(file: Option<PathBuf>) -> PrNews {
        let repos = file.as_deref().map(read).unwrap_or_default();

        PrNews {
            file,
            repos: Mutex::new(repos),
        }
    }

    /// Records the open `prs` of `main`. The first listing of `main` only marks every PR as seen.
    /// A later listing marks the unseen PRs of authors other than the GitHub user `user` as new and drops the new PRs it does not list.
    pub fn record(&self, main: &str, prs: &[Pr], user: Option<&str>) {
        let listed: BTreeSet<u64> = prs.iter().map(|pr| pr.number).collect();

        self.update(|repos| {
            let Some(record) = repos.get_mut(main) else {
                let first = Record {
                    seen: listed,
                    ..Record::default()
                };

                repos.insert(main.to_string(), first);
                return;
            };

            let unseen: Vec<u64> = prs
                .iter()
                .filter(|pr| !record.seen.contains(&pr.number))
                .filter(|pr| !user.is_some_and(|user| pr.author.eq_ignore_ascii_case(user)))
                .map(|pr| pr.number)
                .collect();

            record.new.extend(unseen);
            record.new.retain(|number| listed.contains(number));
            record.seen.extend(&listed);
        });
    }

    /// The new pull requests of each main checkout that has any, with their numbers ascending.
    pub fn new_prs(&self) -> Vec<NewPrs> {
        self.repos()
            .iter()
            .filter(|(_, record)| !record.new.is_empty())
            .map(|(main, record)| NewPrs {
                repo: main.clone(),
                numbers: record.new.iter().copied().collect(),
            })
            .collect()
    }

    /// Empties the new pull requests of `main`.
    pub fn mark_seen(&self, main: &str) {
        self.update(|repos| {
            if let Some(record) = repos.get_mut(main) {
                record.new.clear();
            }
        });
    }

    /// Runs `change` on the record under the lock, and saves it when it changed.
    fn update(&self, change: impl FnOnce(&mut BTreeMap<String, Record>)) {
        let mut repos = self.repos();
        let before = repos.clone();

        change(&mut repos);

        if *repos != before {
            self.save(&repos);
        }
    }

    /// Writes `repos` to the file, or logs why it cannot.
    fn save(&self, repos: &BTreeMap<String, Record>) {
        let Some(file) = &self.file else {
            return;
        };

        if let Err(error) = write(file, repos) {
            eprintln!("jam-board: cannot write {}: {error}", file.display());
        }
    }

    fn repos(&self) -> MutexGuard<'_, BTreeMap<String, Record>> {
        self.repos.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// The record in `path`, or an empty one when it is missing, unreadable or invalid.
fn read(path: &Path) -> BTreeMap<String, Record> {
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return BTreeMap::new(),
        Err(error) => {
            eprintln!("jam-board: cannot read {}: {error}", path.display());
            return BTreeMap::new();
        }
    };

    match serde_json::from_str::<File>(&text) {
        Ok(file) => file.repos,
        Err(error) => {
            eprintln!("jam-board: cannot read {}: {error}", path.display());
            BTreeMap::new()
        }
    }
}

/// Writes `repos` to a `.tmp` file next to `path`, then renames it over `path`.
fn write(path: &Path, repos: &BTreeMap<String, Record>) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }

    let mut temp = path.as_os_str().to_owned();
    temp.push(".tmp");
    let temp = PathBuf::from(temp);

    let text = serde_json::to_string_pretty(&File {
        repos: repos.clone(),
    })?;

    let written = fs::write(&temp, text).and_then(|()| fs::rename(&temp, path));

    if written.is_err() {
        let _ = fs::remove_file(&temp);
    }

    written
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;
    use crate::server::prs::{Ci, Review};

    /// The open PR `number` by `author`.
    fn pr(number: u64, author: &str) -> Pr {
        Pr {
            number,
            title: format!("PR {number}"),
            author: author.to_string(),
            base: "main".to_string(),
            branch: format!("pr-{number}"),
            head: String::new(),
            draft: false,
            additions: 0,
            deletions: 0,
            url: format!("https://github.com/o/r/pull/{number}"),
            ci: Ci::None,
            review: Review::None,
            reviewers: Vec::new(),
            review_requested: false,
        }
    }

    /// The open PRs `numbers`, all by `alice`.
    fn by_alice(numbers: &[u64]) -> Vec<Pr> {
        numbers.iter().map(|number| pr(*number, "alice")).collect()
    }

    /// The new PRs `numbers` of `repo`.
    fn new_prs(repo: &str, numbers: &[u64]) -> NewPrs {
        NewPrs {
            repo: repo.to_string(),
            numbers: numbers.to_vec(),
        }
    }

    /// The JSON in the file at `path`.
    fn parsed(path: &Path) -> Value {
        serde_json::from_str(&fs::read_to_string(path).unwrap()).unwrap()
    }

    #[test]
    fn the_first_record_marks_nothing() {
        let news = PrNews::load(None);

        news.record("/m", &by_alice(&[1, 2]), Some("me"));

        assert_eq!(news.new_prs(), vec![]);
    }

    #[test]
    fn an_unseen_pr_by_someone_else_is_new() {
        let news = PrNews::load(None);

        news.record("/m", &by_alice(&[1]), Some("me"));
        news.record("/m", &by_alice(&[1, 2]), Some("me"));

        assert_eq!(news.new_prs(), vec![new_prs("/m", &[2])]);
    }

    #[test]
    fn my_own_new_pr_is_not_new() {
        let news = PrNews::load(None);
        let listing = vec![pr(1, "alice"), pr(2, "me"), pr(3, "Me")];

        news.record("/m", &by_alice(&[1]), Some("me"));
        news.record("/m", &listing, Some("me"));

        assert_eq!(news.new_prs(), vec![]);

        news.record("/m", &listing, Some("me"));

        assert_eq!(news.new_prs(), vec![]);
    }

    #[test]
    fn a_merged_and_a_new_pr_keep_the_count_and_still_mark() {
        let news = PrNews::load(None);

        news.record("/m", &by_alice(&[1, 2]), Some("me"));
        news.record("/m", &by_alice(&[1, 3]), Some("me"));

        assert_eq!(news.new_prs(), vec![new_prs("/m", &[3])]);
    }

    #[test]
    fn a_new_pr_that_closes_leaves_the_new_set() {
        let news = PrNews::load(None);

        news.record("/m", &by_alice(&[1]), Some("me"));
        news.record("/m", &by_alice(&[1, 2]), Some("me"));

        assert_eq!(news.new_prs(), vec![new_prs("/m", &[2])]);

        news.record("/m", &by_alice(&[1]), Some("me"));

        assert_eq!(news.new_prs(), vec![]);
    }

    #[test]
    fn new_prs_are_ascending() {
        let news = PrNews::load(None);

        news.record("/m", &by_alice(&[1]), Some("me"));
        news.record("/m", &by_alice(&[9, 1, 4]), Some("me"));

        assert_eq!(news.new_prs(), vec![new_prs("/m", &[4, 9])]);
    }

    #[test]
    fn mark_seen_clears_only_that_repo() {
        let news = PrNews::load(None);

        for (main, numbers) in [("/m", [1, 2]), ("/n", [5, 6])] {
            news.record(main, &by_alice(&numbers[..1]), Some("me"));
            news.record(main, &by_alice(&numbers), Some("me"));
        }

        news.mark_seen("/m");

        assert_eq!(news.new_prs(), vec![new_prs("/n", &[6])]);

        news.record("/m", &by_alice(&[1, 2]), Some("me"));

        assert_eq!(news.new_prs(), vec![new_prs("/n", &[6])]);
    }

    #[test]
    fn the_record_survives_a_reload() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("pr-news.json");
        let news = PrNews::load(Some(file.clone()));

        news.record("/m", &by_alice(&[1]), Some("me"));
        news.record("/m", &by_alice(&[1, 2]), Some("me"));

        let reloaded = PrNews::load(Some(file.clone()));

        assert_eq!(reloaded.new_prs(), news.new_prs());
        assert_eq!(
            parsed(&file),
            json!({ "repos": { "/m": { "seen": [1, 2], "new": [2] } } })
        );

        reloaded.record("/m", &by_alice(&[1, 2, 3]), Some("me"));

        assert_eq!(reloaded.new_prs(), vec![new_prs("/m", &[2, 3])]);

        reloaded.mark_seen("/m");

        assert_eq!(PrNews::load(Some(file)).new_prs(), vec![]);
    }

    #[test]
    fn an_invalid_file_loads_empty_and_the_next_record_is_a_baseline() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("pr-news.json");
        fs::write(&file, "{").unwrap();

        let news = PrNews::load(Some(file.clone()));

        assert_eq!(news.new_prs(), vec![]);

        news.record("/m", &by_alice(&[1, 2]), Some("me"));

        assert_eq!(news.new_prs(), vec![]);
        assert_eq!(
            parsed(&file),
            json!({ "repos": { "/m": { "seen": [1, 2], "new": [] } } })
        );

        news.record("/m", &by_alice(&[1, 2, 3]), Some("me"));

        assert_eq!(news.new_prs(), vec![new_prs("/m", &[3])]);
    }
}
