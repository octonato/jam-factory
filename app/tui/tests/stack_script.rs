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
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use serde_json::{Value, json};
use tempfile::TempDir;

/// The path of the `claude-plugin/scripts/stack.sh` script.
const SCRIPT: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../claude-plugin/scripts/stack.sh"
);

/// A main checkout with the worktree `my a` on `me/a` and its child `b` on `me/b`.
struct Stack {
    _tmp: TempDir,
    main: PathBuf,
    a: PathBuf,
    b: PathBuf,
}

impl Stack {
    fn new() -> Stack {
        let tmp = tempfile::tempdir().unwrap();
        let root = fs::canonicalize(tmp.path()).unwrap();
        let main = root.join("main");
        let a = root.join("my a");
        let b = root.join("b");

        fs::create_dir(&main).unwrap();
        git(&main, &["init", "-q", "-b", "main"]);
        commit(&main, "init");

        git(&main, &["worktree", "add", "-q", "-b", "me/a", "../my a"]);
        ok(&a, &["set", "main", "main"]);
        commit(&a, "a1");

        git(&a, &["worktree", "add", "-q", "-b", "me/b", "../b"]);
        ok(&b, &["set", "me/a", "me/a"]);
        commit(&b, "b1");

        Stack {
            _tmp: tmp,
            main,
            a,
            b,
        }
    }
}

/// The command `program` in `dir`, without the user and system git config.
fn command(program: &str, dir: &Path) -> Command {
    let mut command = Command::new(program);

    command
        .current_dir(dir)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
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

/// Commits a new file named `name` in `dir`, and gives the full sha.
fn commit(dir: &Path, name: &str) -> String {
    fs::write(dir.join(name), name).unwrap();
    git(dir, &["add", name]);
    git(dir, &["commit", "-q", "-m", name]);

    git(dir, &["rev-parse", "HEAD"])
}

fn run(dir: &Path, args: &[&str]) -> Output {
    command("sh", dir).arg(SCRIPT).args(args).output().unwrap()
}

/// The stdout of a `stack.sh args` run in `dir` that succeeds.
fn ok(dir: &Path, args: &[&str]) -> String {
    let output = run(dir, args);

    assert!(output.status.success(), "{args:?}: {output:?}");
    String::from_utf8(output.stdout).unwrap()
}

/// The value of `field` in the output of `stack.sh args` in `dir`.
fn field(dir: &Path, args: &[&str], field: &str) -> String {
    let prefix = format!("{field}: ");

    ok(dir, args)
        .lines()
        .find_map(|line| line.strip_prefix(&prefix))
        .unwrap()
        .to_string()
}

fn state(dir: &Path) -> String {
    field(dir, &["show"], "state")
}

fn stack_file(dir: &Path) -> Value {
    let text = fs::read_to_string(dir.join(".jam-factory/stack.json")).unwrap();

    serde_json::from_str(&text).unwrap()
}

/// Rebases `dir` onto the target of its parent, and records it.
fn rebase(dir: &Path) {
    let target = field(dir, &["show"], "target");
    let fork = field(dir, &["show"], "fork");
    let parent = field(dir, &["show"], "parent");

    git(dir, &["rebase", "-q", "--onto", &target, &fork]);
    ok(dir, &["set", &parent, &target]);
}

/// The subjects of the commits of `dir` that `main` does not hold, oldest first.
fn subjects(dir: &Path) -> Vec<String> {
    git(dir, &["log", "--reverse", "--format=%s", "main..HEAD"])
        .lines()
        .map(str::to_string)
        .collect()
}

#[test]
fn sync_records_head_and_lists_the_children() {
    let stack = Stack::new();
    let head = git(&stack.a, &["rev-parse", "HEAD"]);
    let init = git(&stack.main, &["rev-parse", "HEAD"]);

    let output = ok(&stack.a, &["sync"]);

    let child = stack.b.display().to_string();
    let folders: Vec<&str> = child.rsplitn(4, '/').take(3).collect();
    let session = format!("{}/{}/{}", folders[2], folders[1], folders[0]);

    assert_eq!(
        output,
        format!(
            "branch: me/a\nprevious sync point: none\nsync point: {head}\nchild: {child}\nsession: {session}\n"
        )
    );
    assert_eq!(
        stack_file(&stack.a),
        json!({ "parent": "main", "fork": init, "syncPoint": head })
    );
    assert_eq!(git(&stack.a, &["status", "--porcelain"]), "");
}

#[test]
fn a_child_rebases_only_onto_the_sync_point() {
    let stack = Stack::new();
    assert_eq!(state(&stack.b), "unsynced");

    ok(&stack.a, &["sync"]);
    assert_eq!(state(&stack.b), "current");

    commit(&stack.a, "a2");
    assert_eq!(state(&stack.b), "current");

    ok(&stack.a, &["sync"]);
    commit(&stack.a, "a3");
    assert_eq!(state(&stack.b), "rebase");

    rebase(&stack.b);

    assert_eq!(state(&stack.b), "current");
    assert_eq!(subjects(&stack.b), ["a1", "a2", "b1"]);
}

#[test]
fn a_rewritten_parent_must_sync_before_the_child_rebases() {
    let stack = Stack::new();
    ok(&stack.a, &["sync"]);

    git(&stack.a, &["commit", "-q", "--amend", "-m", "a1 amended"]);
    assert_eq!(state(&stack.b), "rewritten");
    assert!(ok(&stack.a, &["hook"]).contains("me/a was rewritten after its last sync"));
    assert!(ok(&stack.b, &["hook"]).contains("the parent me/a was rewritten"));

    ok(&stack.a, &["sync"]);
    assert_eq!(state(&stack.b), "rebase");
    assert_eq!(ok(&stack.a, &["hook"]), "");

    rebase(&stack.b);
    assert_eq!(subjects(&stack.b), ["a1 amended", "b1"]);
}

#[test]
fn a_child_of_a_squash_merged_parent_moves_onto_main() {
    let stack = Stack::new();
    ok(&stack.b, &["sync"]);
    let sync_point = stack_file(&stack.b)["syncPoint"].clone();

    git(&stack.main, &["merge", "-q", "--squash", "me/a"]);
    git(&stack.main, &["commit", "-q", "-m", "squashed a"]);
    git(&stack.main, &["worktree", "remove", "../my a"]);
    git(&stack.main, &["branch", "-q", "-D", "me/a"]);

    assert_eq!(state(&stack.b), "gone");
    assert!(ok(&stack.b, &["hook"]).contains("the parent me/a no longer exists"));

    let to_main = ["show", "main"];
    assert_eq!(field(&stack.b, &to_main, "state"), "rebase");

    let target = field(&stack.b, &to_main, "target");
    let fork = field(&stack.b, &to_main, "fork");
    git(&stack.b, &["rebase", "-q", "--onto", &target, &fork]);
    ok(&stack.b, &["set", "main", &target]);

    assert_eq!(state(&stack.b), "current");
    assert_eq!(subjects(&stack.b), ["b1"]);
    assert_eq!(
        stack_file(&stack.b),
        json!({ "parent": "main", "fork": target, "syncPoint": sync_point })
    );
}

#[test]
fn a_root_follows_the_tip_of_main_without_a_hook_report() {
    let stack = Stack::new();
    assert_eq!(state(&stack.a), "current");

    let tip = commit(&stack.main, "main2");

    assert_eq!(state(&stack.a), "rebase");
    assert_eq!(field(&stack.a, &["show"], "target"), tip);
    assert_eq!(ok(&stack.a, &["hook"]), "");
}

#[test]
fn a_manual_rebase_leaves_only_the_fork_to_record() {
    let stack = Stack::new();
    commit(&stack.a, "a2");
    ok(&stack.a, &["sync"]);

    git(&stack.b, &["rebase", "-q", "me/a"]);
    assert_eq!(state(&stack.b), "record");

    let target = field(&stack.b, &["show"], "target");
    ok(&stack.b, &["set", "me/a", &target]);
    assert_eq!(state(&stack.b), "current");
}

#[test]
fn a_child_created_after_the_sync_point_is_current() {
    let stack = Stack::new();
    ok(&stack.a, &["sync"]);
    commit(&stack.a, "a2");

    let c = stack.a.with_file_name("c");
    git(&stack.a, &["worktree", "add", "-q", "-b", "me/c", "../c"]);
    ok(&c, &["set", "me/a", "me/a"]);
    commit(&c, "c1");

    assert_eq!(state(&c), "current");
    assert_eq!(ok(&c, &["hook"]), "");
}

#[test]
fn a_child_drops_the_commits_its_parent_dropped() {
    let stack = Stack::new();
    commit(&stack.a, "a2");
    ok(&stack.a, &["sync"]);
    rebase(&stack.b);
    assert_eq!(subjects(&stack.b), ["a1", "a2", "b1"]);

    git(&stack.a, &["reset", "-q", "--hard", "HEAD~1"]);
    ok(&stack.a, &["sync"]);
    assert_eq!(state(&stack.b), "rebase");

    rebase(&stack.b);
    assert_eq!(subjects(&stack.b), ["a1", "b1"]);
}

#[test]
fn the_hook_offers_the_rebase_after_a_sync() {
    let stack = Stack::new();
    assert_eq!(ok(&stack.b, &["hook"]), "");

    let head = commit(&stack.a, "a2");
    ok(&stack.a, &["sync"]);

    let report = ok(&stack.b, &["hook"]);
    assert_eq!(report.lines().count(), 1, "{report}");
    assert!(
        report.contains(&format!("me/a has a new sync point, {}", &head[..7])),
        "{report}"
    );
    assert!(report.contains("/jam:rebase"), "{report}");
}

#[test]
fn the_hook_is_silent_without_a_stack_file_or_a_repo() {
    let stack = Stack::new();
    let outside = tempfile::tempdir().unwrap();

    for dir in [stack.main.as_path(), outside.path()] {
        let output = run(dir, &["hook"]);

        assert!(output.status.success(), "{output:?}");
        assert!(output.stdout.is_empty(), "{output:?}");
        assert!(output.stderr.is_empty(), "{output:?}");
    }
}

#[test]
fn a_worktree_without_a_stack_file_syncs_with_main_as_its_parent() {
    let stack = Stack::new();
    let fork = git(&stack.main, &["rev-parse", "HEAD"]);
    fs::remove_file(stack.a.join(".jam-factory/stack.json")).unwrap();

    ok(&stack.a, &["sync"]);

    let file = stack_file(&stack.a);
    assert_eq!(file["parent"], "main");
    assert_eq!(file["fork"], fork);
}

#[test]
fn sync_refuses_the_main_branch_and_a_detached_head() {
    let stack = Stack::new();
    git(&stack.a, &["checkout", "-q", "--detach"]);

    for dir in [&stack.main, &stack.a] {
        let output = run(dir, &["sync"]);

        assert_eq!(output.status.code(), Some(1), "{output:?}");
        assert!(!output.stderr.is_empty());
    }

    assert_eq!(stack_file(&stack.a).get("syncPoint"), None);
}

#[test]
fn set_refuses_an_unknown_parent_or_fork() {
    let stack = Stack::new();
    let before = stack_file(&stack.b);

    for args in [["set", "me/x", "HEAD"], ["set", "me/a", "nope"]] {
        assert_eq!(run(&stack.b, &args).status.code(), Some(1), "{args:?}");
    }

    assert_eq!(stack_file(&stack.b), before);
}
