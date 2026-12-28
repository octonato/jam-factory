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

//! A blocking HTTP client of the `jam-factory-server` API on `127.0.0.1`.

use std::io::{self, Read, Write};
use std::net::{Ipv4Addr, TcpStream};
use std::time::Duration;

use percent_encoding::{NON_ALPHANUMERIC, utf8_percent_encode};
use serde::de::DeserializeOwned;

use crate::model::{Issue, Marks, PathReply, PrsReply, RepoGithub, ReposReply, WorktreeStats};

/// The read timeout of every call but the ones that run `gh` or change worktrees.
const TIMEOUT: Duration = Duration::from_secs(5);

/// The read timeout of the calls that run `gh` or change worktrees.
const LIST_TIMEOUT: Duration = Duration::from_secs(120);

/// The most headers a reply may have.
const MAX_HEADERS: usize = 32;

/// A page of the dashboard.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Page {
    /// The page of a worktree.
    Worktree { worktree: String },
    /// The PRs page of the main checkout `main`.
    Prs { main: String },
    /// The page of the PR `number` of the main checkout `main`.
    Pr { main: String, number: u64 },
}

/// The calls the TUI makes to `jam-factory-server`.
pub trait Api: Send + Sync {
    /// The main checkouts with their linked worktrees.
    fn repos(&self) -> Result<ReposReply, String>;

    /// The open PRs of the main checkout `main`. Reads the server's cache when `cached`, else lists with `gh`.
    fn prs(&self, main: &str, cached: bool) -> Result<PrsReply, String>;

    /// The newest open issues of the main checkout `main`, listed with `gh`.
    fn issues(&self, main: &str) -> Result<Vec<Issue>, String>;

    /// The action marks of the worktrees.
    fn marks(&self) -> Result<Marks, String>;

    /// The stats of the linked worktree `worktree`.
    fn worktree_stats(&self, worktree: &str) -> Result<WorktreeStats, String>;

    /// The GitHub data of the main checkout `main`, or `None` when the server has none cached. Reads the server's cache when `cached`, else fetches with `gh`.
    fn github(&self, main: &str, cached: bool) -> Result<Option<RepoGithub>, String>;

    /// Checks out the PR `number` of the main checkout `main` into a worktree, and gives its path.
    fn checkout(&self, main: &str, number: u64) -> Result<String, String>;

    /// Creates the worktree `name` of the main checkout `main` on a new branch, with the note of the issue `issue` if any, and gives its path.
    /// The branch starts from the branch of the worktree `parent`, else from the main checkout.
    fn add_worktree(
        &self,
        main: &str,
        name: &str,
        issue: Option<u64>,
        parent: Option<&str>,
    ) -> Result<String, String>;

    /// Opens `worktree` in `tool`.
    fn open(&self, tool: &str, worktree: &str) -> Result<(), String>;

    /// Dismisses the action mark of the PR `number` in `worktree`.
    fn dismiss(&self, worktree: &str, number: u64) -> Result<(), String>;

    /// Marks the new PRs of the main checkout `main` as seen.
    fn seen(&self, main: &str) -> Result<(), String>;

    /// Removes the linked `worktree` and its branch. Without `force`, the server refuses an unmerged worktree.
    fn remove(&self, worktree: &str, force: bool) -> Result<(), String>;

    /// The URL of the dashboard page `page`.
    fn page_url(&self, page: &Page) -> String;
}

/// An `Api` that calls the server on `127.0.0.1:{port}`, with one connection per call.
pub struct Client {
    port: u16,
}

impl Client {
    /// A client of the server on `127.0.0.1:{port}`.
    pub fn new(port: u16) -> Client {
        Client { port }
    }

    /// The JSON reply to `GET target`, read within `timeout`.
    fn get<T: DeserializeOwned>(&self, target: &str, timeout: Duration) -> Result<T, String> {
        let body = self.call("GET", target, timeout)?;

        serde_json::from_slice(&body).map_err(|error| format!("Bad reply to GET {target}: {error}"))
    }

    /// Sends `POST target` with an empty body, and reads the reply within `timeout`.
    fn post(&self, target: &str, timeout: Duration) -> Result<(), String> {
        self.call("POST", target, timeout).map(|_| ())
    }

    /// The JSON reply to `POST target` with an empty body, read within `timeout`.
    fn post_json<T: DeserializeOwned>(&self, target: &str, timeout: Duration) -> Result<T, String> {
        let body = self.call("POST", target, timeout)?;

        serde_json::from_slice(&body)
            .map_err(|error| format!("Bad reply to POST {target}: {error}"))
    }

    /// The body of the 2xx reply to `method target`, read within `timeout`.
    fn call(&self, method: &str, target: &str, timeout: Duration) -> Result<Vec<u8>, String> {
        let port = self.port;
        let failed = |error: io::Error| format!("{method} {target} failed: {error}");

        let mut stream = TcpStream::connect((Ipv4Addr::LOCALHOST, port))
            .map_err(|_| format!("jam-factory-server not reachable on port {port}"))?;

        stream.set_read_timeout(Some(timeout)).map_err(failed)?;
        stream.set_write_timeout(Some(TIMEOUT)).map_err(failed)?;

        let length = if method == "POST" {
            "Content-Length: 0\r\n"
        } else {
            ""
        };
        let request = format!(
            "{method} {target} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n{length}Connection: close\r\n\r\n"
        );
        stream.write_all(request.as_bytes()).map_err(failed)?;

        let mut reply = Vec::new();
        stream.read_to_end(&mut reply).map_err(failed)?;

        body(&reply)
    }
}

impl Api for Client {
    fn repos(&self) -> Result<ReposReply, String> {
        self.get("/api/repos", TIMEOUT)
    }

    fn prs(&self, main: &str, cached: bool) -> Result<PrsReply, String> {
        let path = encode(main);

        if cached {
            self.get(&format!("/api/prs/cached?path={path}"), TIMEOUT)
        } else {
            self.get(&format!("/api/prs?path={path}"), LIST_TIMEOUT)
        }
    }

    fn issues(&self, main: &str) -> Result<Vec<Issue>, String> {
        let path = encode(main);

        self.get(&format!("/api/issues?path={path}"), LIST_TIMEOUT)
    }

    fn marks(&self) -> Result<Marks, String> {
        self.get("/api/notifications", TIMEOUT)
    }

    fn worktree_stats(&self, worktree: &str) -> Result<WorktreeStats, String> {
        let path = encode(worktree);

        self.get(
            &format!("/api/worktrees/stats?worktree={path}"),
            LIST_TIMEOUT,
        )
    }

    fn github(&self, main: &str, cached: bool) -> Result<Option<RepoGithub>, String> {
        let path = encode(main);

        if cached {
            self.get(&format!("/api/repos/github/cached?path={path}"), TIMEOUT)
        } else {
            self.get(&format!("/api/repos/github?path={path}"), LIST_TIMEOUT)
        }
    }

    fn checkout(&self, main: &str, number: u64) -> Result<String, String> {
        let path = encode(main);
        let target = format!("/api/prs/checkout?path={path}&number={number}");

        self.post_json::<PathReply>(&target, LIST_TIMEOUT)
            .map(|reply| reply.path)
    }

    fn add_worktree(
        &self,
        main: &str,
        name: &str,
        issue: Option<u64>,
        parent: Option<&str>,
    ) -> Result<String, String> {
        let issue = issue.map_or_else(String::new, |number| format!("&issue={number}"));
        let parent = parent.map_or_else(String::new, |path| format!("&parent={}", encode(path)));
        let target = format!(
            "/api/worktrees?path={}&name={}{issue}{parent}",
            encode(main),
            encode(name)
        );

        self.post_json::<PathReply>(&target, LIST_TIMEOUT)
            .map(|reply| reply.path)
    }

    fn open(&self, tool: &str, worktree: &str) -> Result<(), String> {
        let target = format!("/api/open/{}?path={}", encode(tool), encode(worktree));

        self.post(&target, TIMEOUT)
    }

    fn dismiss(&self, worktree: &str, number: u64) -> Result<(), String> {
        let path = encode(worktree);
        let target = format!("/api/notifications/dismiss?path={path}&number={number}");

        self.post(&target, TIMEOUT)
    }

    fn seen(&self, main: &str) -> Result<(), String> {
        let path = encode(main);

        self.post(&format!("/api/prs/seen?path={path}"), TIMEOUT)
    }

    fn remove(&self, worktree: &str, force: bool) -> Result<(), String> {
        let path = encode(worktree);
        let force = if force { "&force=true" } else { "" };

        self.post(
            &format!("/api/worktrees/remove?path={path}{force}"),
            LIST_TIMEOUT,
        )
    }

    fn page_url(&self, page: &Page) -> String {
        let route = match page {
            Page::Worktree { worktree } => format!("worktree/{}", encode(worktree)),
            Page::Prs { main } => format!("prs/{}", encode(main)),
            Page::Pr { main, number } => format!("pr/{}/{number}", encode(main)),
        };

        format!("http://127.0.0.1:{}/dashboard.html#/{route}", self.port)
    }
}

/// The body of the 2xx reply `reply`. On any other status, its body text, or `HTTP {status}` when the body is empty.
fn body(reply: &[u8]) -> Result<Vec<u8>, String> {
    let mut headers = [httparse::EMPTY_HEADER; MAX_HEADERS];
    let mut response = httparse::Response::new(&mut headers);

    let start = match response.parse(reply) {
        Ok(httparse::Status::Complete(start)) => start,
        Ok(httparse::Status::Partial) => {
            return Err("Incomplete reply from jam-factory-server".to_string());
        }
        Err(error) => return Err(format!("Bad reply from jam-factory-server: {error}")),
    };

    let status = response.code.unwrap_or_default();
    let body = &reply[start..];

    if (200..300).contains(&status) {
        return Ok(body.to_vec());
    }

    let text = String::from_utf8_lossy(body).trim().to_string();

    if text.is_empty() {
        Err(format!("HTTP {status}"))
    } else {
        Err(text)
    }
}

/// `value` with every byte but ASCII letters and digits percent-encoded.
fn encode(value: &str) -> String {
    utf8_percent_encode(value, NON_ALPHANUMERIC).to_string()
}

#[cfg(test)]
mod tests {
    use std::io::{BufRead, BufReader, Write};
    use std::net::{TcpListener, TcpStream};
    use std::sync::mpsc::{self, Receiver};
    use std::thread;
    use std::time::Duration;

    use percent_encoding::percent_decode_str;

    use super::*;
    use crate::model::{Ci, Mark, Pr, Repo, Review, Worktree, WorktreeStats};

    const WAIT: Duration = Duration::from_secs(5);

    /// A server on a free port that answers each connection with the next canned reply.
    struct Stub {
        port: u16,
        requests: Receiver<String>,
    }

    impl Stub {
        /// Serves `replies`, one per connection, and records the head of each request.
        fn serve(replies: Vec<String>) -> Stub {
            let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
            let port = listener.local_addr().unwrap().port();
            let (sender, requests) = mpsc::channel();

            thread::spawn(move || {
                for reply in replies {
                    let (mut stream, _) = listener.accept().unwrap();
                    let _ = sender.send(read_head(&stream));
                    let _ = stream.write_all(reply.as_bytes());
                }
            });

            Stub { port, requests }
        }

        /// A client of this server.
        fn client(&self) -> Client {
            Client::new(self.port)
        }

        /// The head of the next request this server received.
        fn request(&self) -> String {
            self.requests.recv_timeout(WAIT).unwrap()
        }
    }

    /// The request line and the headers of the request on `stream`, up to the blank line.
    fn read_head(stream: &TcpStream) -> String {
        let mut reader = BufReader::new(stream);
        let mut head = String::new();
        let mut line = String::new();

        while reader.read_line(&mut line).unwrap_or(0) > 0 {
            head.push_str(&line);

            if line == "\r\n" {
                break;
            }

            line.clear();
        }

        head
    }

    /// An HTTP reply with `status` and `body`.
    fn reply(status: &str, body: &str) -> String {
        format!(
            "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        )
    }

    /// A `200 OK` reply with `body`.
    fn ok(body: &str) -> String {
        reply("200 OK", body)
    }

    /// The target in the request line of `head`.
    fn target(head: &str) -> &str {
        head.split(' ').nth(1).unwrap_or_default()
    }

    /// The value of the header `name` in `head`, if any.
    fn header<'a>(head: &'a str, name: &str) -> Option<&'a str> {
        head.lines()
            .skip(1)
            .filter_map(|line| line.split_once(": "))
            .find(|(key, _)| key.eq_ignore_ascii_case(name))
            .map(|(_, value)| value)
    }

    /// The percent-decoded value of the field `name` in the query of `target`.
    fn query_field(target: &str, name: &str) -> Option<String> {
        let query = target.split_once('?').map_or("", |(_, query)| query);

        query
            .split('&')
            .filter_map(|pair| pair.split_once('='))
            .find(|(key, _)| *key == name)
            .and_then(|(_, value)| percent_decode_str(value).decode_utf8().ok())
            .map(|value| value.into_owned())
    }

    #[test]
    fn repos_parses_the_reply() {
        let body = r#"{"error":null,"repos":[{"org":"o","repo":"r","path":"/m","github":"o/r","name":"Our","branch":"main","error":null,"worktrees":[{"path":"/w","branch":"o/f","head":null}]}]}"#;
        let stub = Stub::serve(vec![ok(body)]);

        let reply = stub.client().repos();

        assert_eq!(
            reply,
            Ok(ReposReply {
                error: None,
                repos: vec![Repo {
                    org: "o".to_string(),
                    repo: "r".to_string(),
                    path: "/m".to_string(),
                    github: "o/r".to_string(),
                    name: Some("Our".to_string()),
                    error: None,
                    worktrees: vec![Worktree {
                        path: "/w".to_string(),
                        branch: Some("o/f".to_string()),
                        head: None,
                        parent: None,
                    }],
                }],
            })
        );
        assert!(stub.request().starts_with("GET /api/repos HTTP/1.1\r\n"));
    }

    #[test]
    fn cached_prs_before_the_first_listing_are_none() {
        let stub = Stub::serve(vec![ok(r#"{"error":null,"prs":null}"#)]);

        let reply = stub.client().prs("/m", true);

        assert_eq!(
            reply,
            Ok(PrsReply {
                error: None,
                prs: None,
            })
        );
        assert!(
            stub.request()
                .starts_with("GET /api/prs/cached?path=%2Fm HTTP/1.1\r\n")
        );
    }

    #[test]
    fn prs_parse_ci_and_review() {
        let body = r#"{"error":null,"prs":[{"number":12,"title":"Fix it","author":"alice","base":"main","branch":"o/f","head":"bbb","draft":true,"additions":3,"deletions":1,"url":"https://github.com/o/r/pull/12","ci":"failing","review":"changes-requested","reviewers":[{"login":"bob","state":"CHANGES_REQUESTED"}],"reviewRequested":true}]}"#;
        let stub = Stub::serve(vec![ok(body)]);

        let reply = stub.client().prs("/m", false).unwrap();

        assert_eq!(reply.error, None);
        assert_eq!(
            reply.prs,
            Some(vec![Pr {
                number: 12,
                title: "Fix it".to_string(),
                author: "alice".to_string(),
                branch: "o/f".to_string(),
                draft: true,
                ci: Ci::Failing,
                review: Review::ChangesRequested,
                additions: 3,
                deletions: 1,
                review_requested: true,
            }])
        );
        assert!(
            stub.request()
                .starts_with("GET /api/prs?path=%2Fm HTTP/1.1\r\n")
        );

        for (text, ci) in [
            ("none", Ci::None),
            ("passing", Ci::Passing),
            ("pending", Ci::Pending),
        ] {
            assert_eq!(
                serde_json::from_str::<Ci>(&format!("\"{text}\"")).ok(),
                Some(ci)
            );
        }

        for (text, review) in [
            ("none", Review::None),
            ("commented", Review::Commented),
            ("review-required", Review::ReviewRequired),
            ("approved", Review::Approved),
        ] {
            assert_eq!(
                serde_json::from_str::<Review>(&format!("\"{text}\"")).ok(),
                Some(review)
            );
        }
    }

    #[test]
    fn worktree_stats_parses_one_entry() {
        let body = r#"{"path":"/w/a","title":"feat: a","additions":3,"deletions":1,"merged":true}"#;
        let stub = Stub::serve(vec![ok(body)]);

        assert_eq!(
            stub.client().worktree_stats("/w/a"),
            Ok(WorktreeStats {
                path: "/w/a".to_string(),
                title: Some("feat: a".to_string()),
                additions: Some(3),
                deletions: Some(1),
                merged: true,
                stack: None,
            })
        );
        assert_eq!(
            target(&stub.request()),
            "/api/worktrees/stats?worktree=%2Fw%2Fa"
        );
    }

    #[test]
    fn marks_default_missing_lists() {
        let stub = Stub::serve(vec![ok(r#"{"notifications":[],"reviewed":[]}"#)]);

        assert_eq!(stub.client().marks(), Ok(Marks::default()));
        assert!(
            stub.request()
                .starts_with("GET /api/notifications HTTP/1.1\r\n")
        );
    }

    #[test]
    fn marks_parse_both_lists() {
        let body = r#"{"notifications":[{"repo":"/m","number":42,"worktree":"/m-fix","head":"bbb"}],"reviewed":[{"repo":"/m","number":42,"worktree":"/m-fix"}],"own":[{"repo":"/m","number":7,"worktree":"/m-own"}]}"#;
        let stub = Stub::serve(vec![ok(body)]);

        let mark = |number, worktree: &str| Mark {
            repo: "/m".to_string(),
            number,
            worktree: worktree.to_string(),
        };

        assert_eq!(
            stub.client().marks(),
            Ok(Marks {
                notifications: vec![mark(42, "/m-fix")],
                own: vec![mark(7, "/m-own")],
                to_submit: Vec::new(),
                new_prs: Vec::new(),
            })
        );
    }

    #[test]
    fn open_and_dismiss_encode_the_path() {
        let path = "/a/b c+d&e";
        let stub = Stub::serve(vec![
            reply("204 No Content", ""),
            reply("204 No Content", ""),
        ]);
        let client = stub.client();

        assert_eq!(client.open("zed", path), Ok(()));
        let open = stub.request();

        assert_eq!(client.dismiss(path, 7), Ok(()));
        let dismiss = stub.request();

        assert_eq!(target(&open), "/api/open/zed?path=%2Fa%2Fb%20c%2Bd%26e");
        assert_eq!(
            target(&dismiss),
            "/api/notifications/dismiss?path=%2Fa%2Fb%20c%2Bd%26e&number=7"
        );
        assert_eq!(
            query_field(target(&dismiss), "number").as_deref(),
            Some("7")
        );

        let host = format!("127.0.0.1:{}", stub.port);

        for head in [&open, &dismiss] {
            assert!(head.starts_with("POST "), "{head}");
            assert_eq!(header(head, "Host"), Some(host.as_str()), "{head}");
            assert_eq!(header(head, "Content-Length"), Some("0"), "{head}");
            assert_eq!(header(head, "Origin"), None, "{head}");
            assert_eq!(query_field(target(head), "path").as_deref(), Some(path));
        }
    }

    #[test]
    fn seen_posts_the_encoded_main() {
        let stub = Stub::serve(vec![reply("204 No Content", "")]);

        assert_eq!(stub.client().seen("/m"), Ok(()));

        let head = stub.request();

        assert!(
            head.starts_with("POST /api/prs/seen?path=%2Fm HTTP/1.1\r\n"),
            "{head}"
        );
        assert_eq!(header(&head, "Content-Length"), Some("0"), "{head}");
        assert_eq!(header(&head, "Origin"), None, "{head}");
    }

    #[test]
    fn remove_sends_force_only_when_asked() {
        let path = "/a/b c";
        let stub = Stub::serve(vec![
            reply("204 No Content", ""),
            reply("204 No Content", ""),
            reply(
                "409 Conflict",
                "The branch fix is not merged into main yet.",
            ),
        ]);
        let client = stub.client();

        assert_eq!(client.remove(path, false), Ok(()));
        let plain = stub.request();

        assert_eq!(client.remove(path, true), Ok(()));
        let forced = stub.request();

        assert_eq!(target(&plain), "/api/worktrees/remove?path=%2Fa%2Fb%20c");
        assert_eq!(
            target(&forced),
            "/api/worktrees/remove?path=%2Fa%2Fb%20c&force=true"
        );
        assert!(plain.starts_with("POST "), "{plain}");

        assert_eq!(
            client.remove(path, false),
            Err("The branch fix is not merged into main yet.".to_string())
        );
    }

    #[test]
    fn github_reads_the_cache_or_fetches() {
        let body = r#"{"name":"r","version":"v1.2.0","prs":3,"error":null,"fetchedAt":"2026-12-09T10:00:00Z"}"#;
        let stub = Stub::serve(vec![ok("null"), ok(body)]);
        let client = stub.client();

        assert_eq!(client.github("/m", true), Ok(None));
        assert!(
            stub.request()
                .starts_with("GET /api/repos/github/cached?path=%2Fm HTTP/1.1\r\n")
        );

        assert_eq!(
            client.github("/m", false),
            Ok(Some(RepoGithub {
                name: Some("r".to_string()),
                version: Some("v1.2.0".to_string()),
                error: None,
            }))
        );
        assert!(
            stub.request()
                .starts_with("GET /api/repos/github?path=%2Fm HTTP/1.1\r\n")
        );
    }

    #[test]
    fn checkout_and_add_worktree_give_the_path() {
        let stub = Stub::serve(vec![
            ok(r#"{"path":"/s/o/r/feat"}"#),
            ok(r#"{"path":"/s/o/r/new one"}"#),
            ok(r#"{"path":"/s/o/r/add-issues-12"}"#),
            ok(r#"{"path":"/s/o/r/child"}"#),
            reply("409 Conflict", "Branch me/x already exists"),
        ]);
        let client = stub.client();

        assert_eq!(client.checkout("/m", 7), Ok("/s/o/r/feat".to_string()));
        let checkout = stub.request();

        assert_eq!(
            client.add_worktree("/m", "new one", None, None),
            Ok("/s/o/r/new one".to_string())
        );
        let add = stub.request();

        assert_eq!(
            client.add_worktree("/m", "add-issues-12", Some(12), None),
            Ok("/s/o/r/add-issues-12".to_string())
        );
        let add_issue = stub.request();

        assert_eq!(
            client.add_worktree("/m", "child", None, Some("/s/o/r/feat")),
            Ok("/s/o/r/child".to_string())
        );
        let add_child = stub.request();

        assert_eq!(target(&checkout), "/api/prs/checkout?path=%2Fm&number=7");
        assert_eq!(target(&add), "/api/worktrees?path=%2Fm&name=new%20one");
        assert_eq!(
            target(&add_issue),
            "/api/worktrees?path=%2Fm&name=add%2Dissues%2D12&issue=12"
        );
        assert_eq!(
            target(&add_child),
            "/api/worktrees?path=%2Fm&name=child&parent=%2Fs%2Fo%2Fr%2Ffeat"
        );

        for head in [&checkout, &add, &add_issue, &add_child] {
            assert!(head.starts_with("POST "), "{head}");
            assert_eq!(header(head, "Content-Length"), Some("0"), "{head}");
        }

        assert_eq!(
            client.add_worktree("/m", "x", None, None),
            Err("Branch me/x already exists".to_string())
        );
    }

    #[test]
    fn issues_list_with_gh_and_parse_the_reply() {
        let body = r#"[{"number":12,"title":"feat(tui): add issues","author":"alice","assignees":["bob","carol"],"body":"Add an Issues tab.","url":"https://github.com/o/r/issues/12","slug":"add-issues-12"}]"#;
        let stub = Stub::serve(vec![
            ok(body),
            reply("500 Internal Server Error", "gh: not logged in"),
        ]);
        let client = stub.client();

        assert_eq!(
            client.issues("/m"),
            Ok(vec![Issue {
                number: 12,
                title: "feat(tui): add issues".to_string(),
                author: "alice".to_string(),
                assignees: vec!["bob".to_string(), "carol".to_string()],
                body: "Add an Issues tab.".to_string(),
                url: "https://github.com/o/r/issues/12".to_string(),
                slug: "add-issues-12".to_string(),
            }])
        );
        assert!(
            stub.request()
                .starts_with("GET /api/issues?path=%2Fm HTTP/1.1\r\n")
        );

        assert_eq!(client.issues("/m"), Err("gh: not logged in".to_string()));
    }

    #[test]
    fn an_error_status_gives_the_body() {
        let stub = Stub::serve(vec![
            reply("500 Internal Server Error", "boom"),
            reply("404 Not Found", ""),
        ]);

        assert_eq!(stub.client().repos(), Err("boom".to_string()));
        assert_eq!(stub.client().dismiss("/w", 7), Err("HTTP 404".to_string()));
    }

    #[test]
    fn the_page_url_encodes_the_path_of_each_page() {
        let client = Client::new(8731);
        let worktree = Page::Worktree {
            worktree: "/w/a b".to_string(),
        };
        let prs = Page::Prs {
            main: "/s/a b".to_string(),
        };
        let pr = Page::Pr {
            main: "/s/a b".to_string(),
            number: 7,
        };

        assert_eq!(
            client.page_url(&worktree),
            "http://127.0.0.1:8731/dashboard.html#/worktree/%2Fw%2Fa%20b"
        );
        assert_eq!(
            client.page_url(&prs),
            "http://127.0.0.1:8731/dashboard.html#/prs/%2Fs%2Fa%20b"
        );
        assert_eq!(
            client.page_url(&pr),
            "http://127.0.0.1:8731/dashboard.html#/pr/%2Fs%2Fa%20b/7"
        );
    }

    #[test]
    fn a_closed_port_is_unreachable() {
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        drop(listener);

        assert_eq!(
            Client::new(port).repos(),
            Err(format!("jam-factory-server not reachable on port {port}"))
        );
    }
}
