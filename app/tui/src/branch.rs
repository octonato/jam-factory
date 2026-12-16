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

//! Refreshes the branch of a worktree: fetches its upstream and resets the branch to it, with the local `git` CLI.

use crate::runner::Runner;

/// The state of a branch against its upstream after a fetch.
#[derive(Debug, Clone, PartialEq)]
pub enum Check {
    /// HEAD is the upstream and the worktree is clean.
    UpToDate { upstream: String },
    /// HEAD differs from the upstream, or the worktree has changes.
    Behind(Reset),
}

/// A reset of the branch of `worktree` to its upstream.
#[derive(Debug, Clone, PartialEq)]
pub struct Reset {
    pub worktree: String,
    pub branch: String,
    pub upstream: String,
    /// The short sha of HEAD.
    pub from: String,
    /// The short sha of the upstream.
    pub to: String,
    /// The full sha of the upstream.
    pub target: String,
}

/// Fetches the upstream of `branch` in `worktree` and compares HEAD and the worktree with it.
pub fn check(runner: &dyn Runner, worktree: &str, branch: &str) -> Result<Check, String> {
    let git = |args: &[&str]| git(runner, worktree, args);

    let upstream = git(&["rev-parse", "--abbrev-ref", "@{upstream}"])
        .map_err(|_| format!("No upstream branch for {branch}"))?;

    git(&["fetch", "--quiet"])?;

    let from = git(&["rev-parse", "--short", "HEAD"])?;
    let to = git(&["rev-parse", "--short", "@{upstream}"])?;
    let changes = git(&["status", "--porcelain"])?;

    if from == to && changes.is_empty() {
        return Ok(Check::UpToDate { upstream });
    }

    let target = git(&["rev-parse", "@{upstream}"])?;

    Ok(Check::Behind(Reset {
        worktree: worktree.to_string(),
        branch: branch.to_string(),
        upstream,
        from,
        to,
        target,
    }))
}

/// Resets the branch and the files of the worktree of `reset` to its upstream.
pub fn reset(runner: &dyn Runner, reset: &Reset) -> Result<(), String> {
    git(runner, &reset.worktree, &["reset", "--hard", &reset.target]).map(|_| ())
}

/// The trimmed stdout of `git` with `args` in `worktree`.
fn git(runner: &dyn Runner, worktree: &str, args: &[&str]) -> Result<String, String> {
    let mut command = vec!["-C".to_string(), worktree.to_string()];
    command.extend(args.iter().map(|arg| arg.to_string()));

    runner
        .run("git", &command)
        .map(|stdout| stdout.trim().to_string())
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use super::*;

    /// A runner that records the git args after `-C {worktree}` and answers them from `replies`.
    struct StubGit {
        replies: Vec<(&'static str, Result<&'static str, &'static str>)>,
        calls: Mutex<Vec<String>>,
    }

    impl StubGit {
        fn new(replies: &[(&'static str, Result<&'static str, &'static str>)]) -> StubGit {
            StubGit {
                replies: replies.to_vec(),
                calls: Mutex::new(Vec::new()),
            }
        }

        fn calls(&self) -> Vec<String> {
            self.calls.lock().unwrap().clone()
        }
    }

    impl Runner for StubGit {
        fn run(&self, program: &str, args: &[String]) -> Result<String, String> {
            assert_eq!(program, "git");
            assert_eq!(args[..2], ["-C".to_string(), "/w/feat".to_string()]);

            let call = args[2..].join(" ");
            self.calls.lock().unwrap().push(call.clone());

            let reply = self
                .replies
                .iter()
                .find(|(command, _)| *command == call)
                .map_or(Ok(""), |(_, reply)| *reply);

            reply.map(str::to_string).map_err(str::to_string)
        }

        fn run_in(
            &self,
            _folder: &str,
            _program: &str,
            _args: &[String],
        ) -> Result<String, String> {
            unreachable!("branch checks run git with -C")
        }
    }

    const UPSTREAM: (&str, Result<&str, &str>) =
        ("rev-parse --abbrev-ref @{upstream}", Ok("origin/feat\n"));

    const HEAD: (&str, Result<&str, &str>) = ("rev-parse --short HEAD", Ok("aaa1111\n"));

    #[test]
    fn a_clean_branch_at_its_upstream_is_up_to_date() {
        let git = StubGit::new(&[
            UPSTREAM,
            HEAD,
            ("rev-parse --short @{upstream}", Ok("aaa1111\n")),
        ]);

        assert_eq!(
            check(&git, "/w/feat", "me/feat"),
            Ok(Check::UpToDate {
                upstream: "origin/feat".to_string(),
            })
        );
        assert_eq!(
            git.calls(),
            vec![
                "rev-parse --abbrev-ref @{upstream}",
                "fetch --quiet",
                "rev-parse --short HEAD",
                "rev-parse --short @{upstream}",
                "status --porcelain",
            ]
        );
    }

    #[test]
    fn a_moved_upstream_or_local_changes_ask_for_a_reset() {
        let moved = StubGit::new(&[
            UPSTREAM,
            HEAD,
            ("rev-parse --short @{upstream}", Ok("bbb2222\n")),
            ("rev-parse @{upstream}", Ok("bbb2222ffff\n")),
        ]);
        let changed = StubGit::new(&[
            UPSTREAM,
            HEAD,
            ("rev-parse --short @{upstream}", Ok("aaa1111\n")),
            ("status --porcelain", Ok(" M src/lib.rs\n")),
            ("rev-parse @{upstream}", Ok("aaa1111ffff\n")),
        ]);

        assert_eq!(
            check(&moved, "/w/feat", "me/feat"),
            Ok(Check::Behind(Reset {
                worktree: "/w/feat".to_string(),
                branch: "me/feat".to_string(),
                upstream: "origin/feat".to_string(),
                from: "aaa1111".to_string(),
                to: "bbb2222".to_string(),
                target: "bbb2222ffff".to_string(),
            }))
        );
        assert!(matches!(
            check(&changed, "/w/feat", "me/feat"),
            Ok(Check::Behind(Reset { to, .. })) if to == "aaa1111"
        ));
    }

    #[test]
    fn no_upstream_or_a_failed_fetch_is_an_error() {
        let no_upstream = StubGit::new(&[(
            "rev-parse --abbrev-ref @{upstream}",
            Err("fatal: no upstream configured"),
        )]);
        let offline = StubGit::new(&[UPSTREAM, ("fetch --quiet", Err("Could not resolve host"))]);

        assert_eq!(
            check(&no_upstream, "/w/feat", "me/feat"),
            Err("No upstream branch for me/feat".to_string())
        );
        assert_eq!(no_upstream.calls().len(), 1);

        assert_eq!(
            check(&offline, "/w/feat", "me/feat"),
            Err("Could not resolve host".to_string())
        );
        assert_eq!(offline.calls().len(), 2);
    }

    #[test]
    fn reset_goes_to_the_fetched_upstream_sha() {
        let git = StubGit::new(&[]);
        let target = Reset {
            worktree: "/w/feat".to_string(),
            branch: "me/feat".to_string(),
            upstream: "origin/feat".to_string(),
            from: "aaa1111".to_string(),
            to: "bbb2222".to_string(),
            target: "bbb2222ffff".to_string(),
        };

        assert_eq!(reset(&git, &target), Ok(()));
        assert_eq!(git.calls(), vec!["reset --hard bbb2222ffff"]);
    }
}
