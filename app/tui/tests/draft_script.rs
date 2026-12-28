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

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use percent_encoding::percent_decode_str;
use tempfile::TempDir;

/// The root of the repository.
const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");

/// The plugins that hold a copy of `scripts/draft.sh`.
const PLUGINS: [&str; 4] = [
    "claude-plugin",
    "codex-plugin",
    "gemini-plugin",
    "antigravity-plugin",
];

/// The stderr of a link without its body.
const BODY_LEFT_OUT: &str = "body left out: the link is too long\n";

/// A temp dir with the draft file `my draft.md`.
struct Draft {
    tmp: TempDir,
}

impl Draft {
    fn new(text: &str) -> Draft {
        let tmp = tempfile::tempdir().unwrap();
        fs::write(tmp.path().join("my draft.md"), text).unwrap();

        Draft { tmp }
    }

    fn pr(&self, repo: &str, base: &str, branch: &str) -> Output {
        run(self.tmp.path(), &["pr", repo, base, branch, "my draft.md"])
    }

    fn issue(&self, repo: &str) -> Output {
        run(self.tmp.path(), &["issue", repo, "my draft.md"])
    }
}

/// The path of the `draft.sh` copy of `plugin`.
fn script(plugin: &str) -> PathBuf {
    Path::new(ROOT).join(plugin).join("scripts/draft.sh")
}

/// The command `program` in `dir`, without the user and system git config.
fn command(program: &str, dir: &Path) -> Command {
    let mut command = Command::new(program);

    command
        .current_dir(dir)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CEILING_DIRECTORIES", std::env::temp_dir())
        .env("GIT_AUTHOR_NAME", "t")
        .env("GIT_AUTHOR_EMAIL", "t@t")
        .env("GIT_COMMITTER_NAME", "t")
        .env("GIT_COMMITTER_EMAIL", "t@t");

    command
}

/// The trimmed stdout of `git args` in `dir`.
fn git(dir: &Path, args: &[&str]) -> String {
    let output = command("git", dir).args(args).output().unwrap();

    assert!(output.status.success(), "git {args:?}: {output:?}");
    String::from_utf8(output.stdout).unwrap().trim().to_string()
}

fn run(dir: &Path, args: &[&str]) -> Output {
    command("sh", dir)
        .arg(script("claude-plugin"))
        .args(args)
        .output()
        .unwrap()
}

/// The stdout of a run that succeeds with an empty stderr.
fn ok(output: Output) -> String {
    assert!(output.status.success(), "{output:?}");
    assert!(output.stderr.is_empty(), "{output:?}");

    String::from_utf8(output.stdout).unwrap()
}

/// Checks that a run fails with a message on stderr and an empty stdout.
fn assert_fails(output: Output) {
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    assert!(output.stdout.is_empty(), "{output:?}");
    assert!(!output.stderr.is_empty(), "{output:?}");
}

/// The decoded value of the query parameter `name` of `link`.
fn param(link: &str, name: &str) -> String {
    let (_, query) = link.trim_end().split_once('?').unwrap();
    let prefix = format!("{name}=");

    let value = query
        .split('&')
        .find_map(|pair| pair.strip_prefix(&prefix))
        .unwrap();

    percent_decode_str(value).decode_utf8().unwrap().to_string()
}

/// A main checkout in `main` and its linked worktree in `my worktree`.
fn worktrees() -> (TempDir, PathBuf, PathBuf) {
    let tmp = tempfile::tempdir().unwrap();
    let root = fs::canonicalize(tmp.path()).unwrap();
    let main = root.join("main");
    let linked = root.join("my worktree");

    fs::create_dir(&main).unwrap();
    git(&main, &["init", "-q", "-b", "main"]);
    git(&main, &["commit", "-q", "--allow-empty", "-m", "init"]);
    git(
        &main,
        &["worktree", "add", "-q", "-b", "me/a", "../my worktree"],
    );

    (tmp, main, linked)
}

#[test]
fn dir_creates_an_ignored_folder_at_the_root_of_the_worktree() {
    let (_tmp, main, linked) = worktrees();
    let subfolder = linked.join("sub/folder");
    fs::create_dir_all(&subfolder).unwrap();

    for (dir, root) in [(&main, &main), (&subfolder, &linked)] {
        let drafts = root.join(".jam-factory/drafts");

        for _ in 0..2 {
            let output = ok(run(dir, &["dir"]));
            assert_eq!(output, format!("{}\n", drafts.display()));
        }

        let ignore = fs::read_to_string(root.join(".jam-factory/.gitignore")).unwrap();
        assert_eq!(ignore, "*\n");

        fs::write(drafts.join("pr.md"), "# t\n").unwrap();
        assert_eq!(git(root, &["status", "--porcelain"]), "");
    }
}

#[test]
fn dir_leaves_an_existing_gitignore_unchanged() {
    let (_tmp, main, _) = worktrees();
    let ignore = main.join(".jam-factory/.gitignore");

    fs::create_dir(main.join(".jam-factory")).unwrap();
    fs::write(&ignore, "drafts/\n!keep").unwrap();

    ok(run(&main, &["dir"]));

    assert!(main.join(".jam-factory/drafts").is_dir());
    assert_eq!(fs::read_to_string(&ignore).unwrap(), "drafts/\n!keep");
}

#[test]
fn dir_fails_outside_a_git_repository() {
    let outside = tempfile::tempdir().unwrap();

    assert_fails(run(outside.path(), &["dir"]));
    assert_eq!(fs::read_dir(outside.path()).unwrap().count(), 0);
}

#[test]
fn pr_and_issue_print_the_link_of_a_small_draft() {
    let draft = Draft::new("# Fix the parser\n\nOne line.\n\n- a_b~c\n");

    assert_eq!(
        ok(draft.pr("my-org/my.repo_1", "release/1.x", "me/fix-#1")),
        "https://github.com/my-org/my.repo_1/compare/release%2F1.x...me%2Ffix-%231\
         ?expand=1&title=Fix%20the%20parser&body=One%20line.%0A%0A-%20a_b~c\n"
    );
    assert_eq!(
        ok(draft.issue("my-org/my.repo_1")),
        "https://github.com/my-org/my.repo_1/issues/new\
         ?title=Fix%20the%20parser&body=One%20line.%0A%0A-%20a_b~c\n"
    );
}

#[test]
fn special_characters_decode_back_to_the_original() {
    let title = r#"a & b # c % d + e ? f = "g" 'h' `i` $j $(k) \l \n %41 é ü 🎉"#;
    let body = format!("{title}\n\n\tindented\ttabs\n# heading\n\n```sh\necho \"$HOME\" \\\n```");
    let draft = Draft::new(&format!("# {title}\n\n{body}\n"));

    for link in [ok(draft.pr("o/r", "main", "me/b")), ok(draft.issue("o/r"))] {
        assert_eq!(param(&link, "title"), title);
        assert_eq!(param(&link, "body"), body);

        let (_, query) = link.trim_end().split_once('?').unwrap();
        let plain = |c: char| c.is_ascii_alphanumeric() || "-._~%=&".contains(c);
        assert!(query.chars().all(plain), "{query}");
    }
}

#[test]
fn the_body_has_no_blank_lines_around_it() {
    for text in ["# t\n  body", "# t\n\n  body\n", "# t\n\n\n\n  body\n\n\n"] {
        let link = ok(Draft::new(text).issue("o/r"));

        assert_eq!(param(&link, "body"), "  body");
    }
}

#[test]
fn an_empty_body_is_not_in_the_link() {
    for text in ["# t", "# t\n", "# t\n\n\n"] {
        assert_eq!(
            ok(Draft::new(text).issue("o/r")),
            "https://github.com/o/r/issues/new?title=t\n"
        );
    }
}

#[test]
fn a_link_over_8000_bytes_leaves_the_body_out() {
    let without_body = "https://github.com/o/r/issues/new?title=t";
    let room = 8000 - without_body.len() - "&body=".len();

    let longest = "a".repeat(room);
    let link = ok(Draft::new(&format!("# t\n\n{longest}\n")).issue("o/r"));
    assert_eq!(link, format!("{without_body}&body={longest}\n"));
    assert_eq!(link.trim_end().len(), 8000);

    let output = Draft::new(&format!("# t\n\n{longest}a\n")).issue("o/r");
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    assert_eq!(
        String::from_utf8(output.stdout).unwrap(),
        format!("{without_body}\n")
    );
    assert_eq!(String::from_utf8(output.stderr).unwrap(), BODY_LEFT_OUT);
}

#[test]
fn a_missing_file_fails() {
    let dir = tempfile::tempdir().unwrap();

    for args in [
        ["pr", "o/r", "main", "b", "nope.md"].as_slice(),
        ["issue", "o/r", "nope.md"].as_slice(),
        ["issue", "o/r", "."].as_slice(),
    ] {
        assert_fails(run(dir.path(), args));
    }
}

#[test]
fn a_draft_without_a_title_fails() {
    for text in [
        "",
        "body\n",
        "\n# t\n",
        "#\n\nbody\n",
        "# \n\nbody\n",
        "#   \n\nbody\n",
        "#t\n",
        "## t\n",
    ] {
        let draft = Draft::new(text);

        assert_fails(draft.pr("o/r", "main", "b"));
        assert_fails(draft.issue("o/r"));
    }
}

#[test]
fn a_repo_that_is_not_owner_and_name_fails() {
    let draft = Draft::new("# t\n");

    for repo in [
        "", "o", "/", "o/", "/r", "o/r/x", "o//r", "o r/x", "o/r?x", "o/r#x", "o/r%2F", "o/é",
        "o/r\n",
    ] {
        assert_fails(draft.pr(repo, "main", "b"));
        assert_fails(draft.issue(repo));
    }
}

#[test]
fn wrong_arguments_fail() {
    let draft = Draft::new("# t\n");

    for args in [
        [].as_slice(),
        ["nope"].as_slice(),
        ["dir", "x"].as_slice(),
        ["pr", "o/r", "main", "my draft.md"].as_slice(),
        ["pr", "o/r", "", "b", "my draft.md"].as_slice(),
        ["pr", "o/r", "main", "", "my draft.md"].as_slice(),
        ["pr", "o/r", "main", "b", "my draft.md", "x"].as_slice(),
        ["issue", "o/r"].as_slice(),
        ["issue", "o/r", "my draft.md", "x"].as_slice(),
    ] {
        assert_fails(run(draft.tmp.path(), args));
    }
}

#[test]
fn the_four_copies_are_identical_and_executable() {
    let original = fs::read(script("claude-plugin")).unwrap();

    for plugin in PLUGINS {
        let copy = script(plugin);
        let mode = fs::metadata(&copy).unwrap().permissions().mode();

        assert!(fs::read(&copy).unwrap() == original, "{plugin} differs");
        assert_eq!(mode & 0o111, 0o111, "{plugin} is not executable");
    }
}
