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

//! Checks that a session's worktree is a configured main checkout or one of its linked worktrees.

use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};

use jam_factory_store::{StoreError, root};
use serde_json::{Map, Value};

use crate::excerpt::{self, Worktree};

const WORKTREE: &str = "worktree";
const WORKTREE_LINE: &str = "worktree ";
const GITDIR_LINE: &str = "gitdir: ";
const GIT_DIR: &str = ".git";
const WORKTREES_DIR: &str = "worktrees";
const COMMONDIR_FILE: &str = "commondir";

/// The number of folders from the org folder of a location down to its checkout.
const LOCATION_DEPTH: usize = 3;

/// Returns the checked `worktree` when it is the main checkout of `{org}/{repo}` in the config of `home`, or one of its linked worktrees.
pub fn allowed_worktree(
    home: &Path,
    org: &str,
    repo: &str,
    worktree: &Path,
) -> Result<Worktree, StoreError> {
    let key = format!("{org}/{repo}");

    let refused = format!(
        "{} is not a configured repo or worktree of {key}",
        worktree.display()
    );

    let forbidden = |cause: String| StoreError::Forbidden(format!("{refused}: {cause}"));

    if !worktree.is_absolute() {
        return Err(forbidden("it is not an absolute path".to_string()));
    }

    let canonical = fs::canonicalize(worktree).map_err(|e| forbidden(e.to_string()))?;

    let entries = root::resolve_repo_entries(home).map_err(|e| forbidden(e.to_string()))?;

    let Some(entry) = entries.into_iter().find(|entry| entry.key == key) else {
        return Err(forbidden(format!("the config has no repo {key}")));
    };

    let location = real_location(&entry.location).map_err(forbidden)?;
    let git_dir = real_dir(&location, [GIT_DIR]).map_err(forbidden)?;

    let main = Worktree {
        path: location,
        git_dir,
    };

    if canonical == main.path {
        return Ok(main);
    }

    match linked_git_dir(&main, &canonical).map_err(forbidden)? {
        Some(git_dir) => Ok(Worktree {
            path: canonical,
            git_dir,
        }),

        None => Err(StoreError::Forbidden(refused)),
    }
}

/// Returns `forbidden` unless the `worktree` of `fields`, when present, is a string that `allowed_worktree` accepts.
pub fn check_session_fields(
    home: &Path,
    org: &str,
    repo: &str,
    fields: &Map<String, Value>,
) -> Result<(), StoreError> {
    let Some(value) = fields.get(WORKTREE) else {
        return Ok(());
    };

    let Some(worktree) = value.as_str() else {
        return Err(StoreError::Forbidden(format!(
            "worktree {value} is not a path"
        )));
    };

    allowed_worktree(home, org, repo, Path::new(worktree)).map(|_| ())
}

/// Returns the canonical `location` when its org, repo and checkout folders are real folders.
fn real_location(location: &Path) -> Result<PathBuf, String> {
    let mut names = Vec::with_capacity(LOCATION_DEPTH);
    let mut parent = location;

    for _ in 0..LOCATION_DEPTH {
        let (Some(name), Some(up)) = (parent.file_name(), parent.parent()) else {
            return Err(format!(
                "{} has no org and repo folders",
                location.display()
            ));
        };

        names.push(name);
        parent = up;
    }

    let parent = fs::canonicalize(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
    let location = real_dir(&parent, names.into_iter().rev())?;

    fs::canonicalize(&location).map_err(|e| format!("{}: {e}", location.display()))
}

/// Returns the git folder of the canonical `worktree` when git lists it as a linked worktree of `main`, and it links back to `main`.
fn linked_git_dir(main: &Worktree, worktree: &Path) -> Result<Option<PathBuf>, String> {
    let listed = excerpt::git(main, &["worktree", "list", "--porcelain", "-z"])
        .map_err(|e| e.to_string())?;

    let is_listed = listed
        .split('\0')
        .filter_map(|line| line.strip_prefix(WORKTREE_LINE))
        .any(|path| fs::canonicalize(path).is_ok_and(|path| path == worktree));

    if !is_listed {
        return Ok(None);
    }

    admin_dir(&main.git_dir, worktree).map(Some)
}

/// Returns the folder in the `worktrees` folder of `git_dir` that the `.git` file of `worktree` names, when its `commondir` resolves to `git_dir`.
fn admin_dir(git_dir: &Path, worktree: &Path) -> Result<PathBuf, String> {
    let link = worktree.join(GIT_DIR);
    let text = read_real_file(&link)?;

    let Some(target) = text.strip_prefix(GITDIR_LINE) else {
        return Err(format!("{} has no gitdir line", link.display()));
    };

    let target = worktree.join(target.strip_suffix('\n').unwrap_or(target));

    let Some(name) = target.file_name() else {
        return Err(format!("{} names no folder", link.display()));
    };

    let admin = real_dir(git_dir, [OsStr::new(WORKTREES_DIR), name])?;

    if fs::canonicalize(&target).ok().as_ref() != Some(&admin) {
        return Err(format!(
            "{} does not link to {}",
            link.display(),
            admin.display()
        ));
    }

    let common = admin.join(COMMONDIR_FILE);
    let text = read_real_file(&common)?;
    let common_dir = admin.join(text.strip_suffix('\n').unwrap_or(&text));

    if fs::canonicalize(common_dir).ok().as_deref() != Some(git_dir) {
        return Err(format!(
            "{} does not resolve to {}",
            common.display(),
            git_dir.display()
        ));
    }

    Ok(admin)
}

/// Returns `base` joined with `names` when each step is a folder and not a symlink.
fn real_dir<N: AsRef<Path>>(
    base: &Path,
    names: impl IntoIterator<Item = N>,
) -> Result<PathBuf, String> {
    let mut path = base.to_path_buf();

    for name in names {
        path.push(name);

        if !not_a_symlink(&path)?.is_dir() {
            return Err(format!("{} is not a folder", path.display()));
        }
    }

    Ok(path)
}

/// Returns the text of `path` when it is a file and not a symlink.
fn read_real_file(path: &Path) -> Result<String, String> {
    if !not_a_symlink(path)?.is_file() {
        return Err(format!("{} is not a file", path.display()));
    }

    fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))
}

/// Returns the metadata of `path`, or an error when it is missing or a symlink.
fn not_a_symlink(path: &Path) -> Result<fs::Metadata, String> {
    let metadata = fs::symlink_metadata(path).map_err(|e| format!("{}: {e}", path.display()))?;

    if metadata.file_type().is_symlink() {
        return Err(format!("{} is a symlink", path.display()));
    }

    Ok(metadata)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    use std::os::unix::fs::symlink;

    use serde_json::json;
    use tempfile::TempDir;

    use crate::excerpt::tests::{commit, git, main_worktree};

    /// Returns a temp home whose config lists `keys` at their default locations.
    pub(crate) fn home(keys: &[&str]) -> TempDir {
        let home = tempfile::tempdir().unwrap();
        let repos: Map<String, Value> = keys
            .iter()
            .map(|key| (key.to_string(), json!({})))
            .collect();

        let dir = home.path().join(".jam-factory");
        fs::create_dir_all(&dir).unwrap();
        fs::write(
            dir.join("config.json"),
            json!({ "repos": repos }).to_string(),
        )
        .unwrap();

        home
    }

    /// Creates a git repo with one commit at the default location of `key` and returns its path.
    pub(crate) fn checkout(home: &Path, key: &str) -> PathBuf {
        let main = home.join("Sources").join(key).join("main");
        fs::create_dir_all(&main).unwrap();

        git(&main, &["init", "-q"]);
        commit(&main, "one\n");

        main
    }

    /// Adds the linked worktree `name` next to `main` and returns its path.
    pub(crate) fn linked(main: &Path, name: &str) -> PathBuf {
        let path = main.with_file_name(name);
        git(main, &["worktree", "add", "-q", path.to_str().unwrap()]);

        path
    }

    fn canonical(path: &Path) -> PathBuf {
        fs::canonicalize(path).unwrap()
    }

    fn fields(value: Value) -> Map<String, Value> {
        match value {
            Value::Object(fields) => fields,
            _ => panic!("not an object: {value}"),
        }
    }

    fn assert_forbidden(result: Result<Worktree, StoreError>, path: &Path) {
        let error = result.unwrap_err();

        assert_eq!(error.code(), "forbidden", "{error}");
        assert!(
            error.to_string().contains(&path.display().to_string()),
            "{error}"
        );
    }

    #[test]
    fn the_main_checkout_is_allowed() {
        let home = home(&["a/b"]);
        let main = checkout(home.path(), "a/b");

        let allowed = allowed_worktree(home.path(), "a", "b", &main).unwrap();

        assert_eq!(allowed.path, canonical(&main));
        assert_eq!(allowed.git_dir, canonical(&main.join(".git")));
    }

    #[test]
    fn a_linked_worktree_is_allowed() {
        let home = home(&["a/b"]);
        let main = checkout(home.path(), "a/b");
        let feature = linked(&main, "feature");

        let allowed = allowed_worktree(home.path(), "a", "b", &feature).unwrap();

        assert_eq!(allowed.path, canonical(&feature));
        assert_eq!(
            allowed.git_dir,
            canonical(&main.join(".git/worktrees/feature"))
        );
    }

    #[test]
    fn the_home_folder_is_forbidden() {
        let home = home(&["a/b"]);
        let main = checkout(home.path(), "a/b");
        linked(&main, "feature");

        let result = allowed_worktree(home.path(), "a", "b", home.path());

        assert_forbidden(result, home.path());
    }

    #[test]
    fn a_worktree_of_another_repo_is_forbidden() {
        let home = home(&["a/b", "c/d"]);
        let ab = checkout(home.path(), "a/b");
        let ab_feature = linked(&ab, "feature");
        let cd = checkout(home.path(), "c/d");

        for worktree in [&ab, &ab_feature] {
            let result = allowed_worktree(home.path(), "c", "d", worktree);

            assert_forbidden(result, worktree);
        }

        assert!(allowed_worktree(home.path(), "c", "d", &cd).is_ok());
    }

    #[test]
    fn an_unconfigured_repo_is_forbidden() {
        let home = home(&["a/b"]);
        let xy = checkout(home.path(), "x/y");

        let result = allowed_worktree(home.path(), "x", "y", &xy);

        assert_forbidden(result, &xy);
    }

    #[test]
    fn a_relative_worktree_is_forbidden() {
        let home = home(&["a/b"]);
        checkout(home.path(), "a/b");

        for worktree in [".", "Sources/a/b/main", ""] {
            let result = allowed_worktree(home.path(), "a", "b", Path::new(worktree));

            assert_eq!(result.unwrap_err().code(), "forbidden", "{worktree:?}");
        }
    }

    #[test]
    fn trailing_slash_and_dot_dot_still_match() {
        let home = home(&["a/b"]);
        let main = checkout(home.path(), "a/b");
        let feature = linked(&main, "feature");

        let cases = [
            (format!("{}/", main.display()), &main),
            (format!("{}/../main", main.display()), &main),
            (format!("{}/", feature.display()), &feature),
            (format!("{}/../feature", main.display()), &feature),
        ];

        for (worktree, expected) in cases {
            let allowed = allowed_worktree(home.path(), "a", "b", Path::new(&worktree)).unwrap();

            assert_eq!(allowed.path, canonical(expected), "{worktree}");
        }
    }

    #[test]
    fn a_symlink_to_a_worktree_matches_it() {
        let home = home(&["a/b"]);
        let main = checkout(home.path(), "a/b");
        let feature = linked(&main, "feature");
        let links = tempfile::tempdir().unwrap();

        for target in [&main, &feature] {
            let link = links.path().join(target.file_name().unwrap());
            symlink(target, &link).unwrap();

            let allowed = allowed_worktree(home.path(), "a", "b", &link).unwrap();

            assert_eq!(allowed.path, canonical(target));
        }
    }

    #[test]
    fn a_broken_repo_entry_does_not_break_the_others() {
        let home = home(&["a/b", "c/d", "e/f"]);
        let cd = checkout(home.path(), "c/d");
        let ef = home.path().join("Sources/e/f/main");
        fs::create_dir_all(&ef).unwrap();

        assert!(allowed_worktree(home.path(), "c", "d", &cd).is_ok());

        let missing = allowed_worktree(home.path(), "a", "b", &cd);
        let not_a_repo = allowed_worktree(home.path(), "e", "f", &cd);

        assert_forbidden(missing, &cd);
        assert_forbidden(not_a_repo, &cd);
    }

    #[test]
    fn a_bad_config_is_forbidden() {
        let home = home(&["a/b"]);
        let main = checkout(home.path(), "a/b");
        fs::write(home.path().join(".jam-factory/config.json"), "not json").unwrap();

        let result = allowed_worktree(home.path(), "a", "b", &main);

        assert_forbidden(result, &main);
    }

    #[test]
    fn a_forged_worktree_entry_is_forbidden() {
        let home = home(&["a/b"]);
        let main = checkout(home.path(), "a/b");
        let victim = tempfile::tempdir().unwrap();

        let admin = main.join(".git/worktrees/evil");
        fs::create_dir_all(&admin).unwrap();
        let gitdir = format!("{}\n", canonical(victim.path()).join(".git").display());
        fs::write(admin.join("gitdir"), gitdir).unwrap();

        let listed =
            excerpt::git(&main_worktree(&main), &["worktree", "list", "--porcelain"]).unwrap();
        assert!(
            listed.contains(&canonical(victim.path()).display().to_string()),
            "{listed}"
        );

        let result = allowed_worktree(home.path(), "a", "b", victim.path());

        assert_forbidden(result, victim.path());
    }

    #[test]
    fn a_symlinked_main_is_forbidden() {
        let home = home(&["a/b"]);
        let xy = checkout(home.path(), "x/y");
        let main = home.path().join("Sources/a/b/main");
        fs::create_dir_all(main.parent().unwrap()).unwrap();

        for target in [home.path(), xy.as_path()] {
            symlink(target, &main).unwrap();

            assert_forbidden(allowed_worktree(home.path(), "a", "b", &main), &main);
            assert_forbidden(allowed_worktree(home.path(), "a", "b", target), target);

            fs::remove_file(&main).unwrap();
        }
    }

    #[test]
    fn a_symlinked_org_or_repo_folder_is_forbidden() {
        for (link, target) in [("Sources/a", "Sources/x"), ("Sources/a/b", "Sources/x/b")] {
            let home = home(&["a/b"]);
            checkout(home.path(), "x/b");

            let link = home.path().join(link);
            fs::create_dir_all(link.parent().unwrap()).unwrap();
            symlink(home.path().join(target), &link).unwrap();

            let main = home.path().join("Sources/a/b/main");

            assert_forbidden(allowed_worktree(home.path(), "a", "b", &main), &main);
        }
    }

    #[test]
    fn a_redirected_git_folder_of_the_main_checkout_is_forbidden() {
        let home = home(&["a/b"]);
        let main = checkout(home.path(), "a/b");
        let xy = checkout(home.path(), "x/y");
        let git_dir = main.join(".git");
        fs::remove_dir_all(&git_dir).unwrap();

        let redirect = format!("gitdir: {}\n", xy.join(".git").display());
        fs::write(&git_dir, redirect).unwrap();

        assert_forbidden(allowed_worktree(home.path(), "a", "b", &main), &main);

        fs::remove_file(&git_dir).unwrap();
        symlink(xy.join(".git"), &git_dir).unwrap();

        assert_forbidden(allowed_worktree(home.path(), "a", "b", &main), &main);
    }

    #[test]
    fn a_redirected_git_file_of_a_linked_worktree_is_forbidden() {
        let home = home(&["a/b"]);
        let main = checkout(home.path(), "a/b");
        let feature = linked(&main, "feature");
        let xy = checkout(home.path(), "x/y");
        linked(&xy, "feature");
        let git_file = feature.join(".git");

        let redirect = format!("gitdir: {}\n", xy.join(".git/worktrees/feature").display());
        fs::write(&git_file, redirect).unwrap();

        assert_forbidden(allowed_worktree(home.path(), "a", "b", &feature), &feature);

        let copy = home.path().join("feature.git");
        let link = format!(
            "gitdir: {}\n",
            main.join(".git/worktrees/feature").display()
        );
        fs::write(&copy, link).unwrap();
        fs::remove_file(&git_file).unwrap();
        symlink(&copy, &git_file).unwrap();

        assert_forbidden(allowed_worktree(home.path(), "a", "b", &feature), &feature);
    }

    #[test]
    fn a_commondir_redirect_is_forbidden() {
        let home = home(&["a/b"]);
        let main = checkout(home.path(), "a/b");
        let feature = linked(&main, "feature");
        let xy = checkout(home.path(), "x/y");

        let commondir = main.join(".git/worktrees/feature/commondir");
        fs::write(&commondir, format!("{}\n", xy.join(".git").display())).unwrap();

        assert_forbidden(allowed_worktree(home.path(), "a", "b", &feature), &feature);
    }

    #[test]
    fn fields_without_worktree_pass() {
        let home = home(&[]);
        let fields = fields(json!({ "stage": "plan", "counts": { "nit": 1 } }));

        assert!(check_session_fields(home.path(), "a", "b", &fields).is_ok());
    }

    #[test]
    fn a_string_worktree_is_checked() {
        let home = home(&["a/b"]);
        let main = checkout(home.path(), "a/b");

        let allowed = fields(json!({ "worktree": main.to_str().unwrap() }));
        let refused = fields(json!({ "worktree": home.path().to_str().unwrap() }));

        assert!(check_session_fields(home.path(), "a", "b", &allowed).is_ok());

        let error = check_session_fields(home.path(), "a", "b", &refused).unwrap_err();
        assert_eq!(error.code(), "forbidden");
    }

    #[test]
    fn a_non_string_worktree_is_forbidden() {
        let home = home(&["a/b"]);
        checkout(home.path(), "a/b");

        for value in [
            json!(3),
            json!(null),
            json!(["/x"]),
            json!({ "path": "/x" }),
        ] {
            let fields = fields(json!({ "worktree": value }));

            let error = check_session_fields(home.path(), "a", "b", &fields).unwrap_err();

            assert_eq!(error.code(), "forbidden", "{value}");
        }
    }
}
