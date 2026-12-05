# Tasks: session-20261205-1757-1609328

### T1: Server route that posts a round and records it
- source: plan task 1
- status: done
- commit: .@abc94b4

Apply the **Global Constraints** of `plan.md` and its **Review Focus** lines that name this task.

**Files:**
- Create: `app/core/src/server/submit.rs`
- Modify: `app/core/src/store.rs` (add `create_file` to `Store`)
- Modify: `app/core/src/mcp_client.rs` (implement `create_file`)
- Modify: `app/core/src/server/fake_store.rs` (implement `create_file`, add a `file` getter)
- Modify: `app/core/tests/server.rs` and the test `SessionStore` in `app/core/src/server/commit.rs` (implement `create_file` as `unreachable!`)
- Modify: `app/core/src/server/mod.rs` (`pub mod submit;`)
- Modify: `app/core/src/server/api.rs` (route in `post`)
- Modify: `claude-plugin/skills/take/state.md`, `README.md` (layout)

**Interfaces:**
- Produces:
  - `Store::create_file(&self, s: &SessionRef, path: &str, content: &str) -> Result<String, StoreError>`: creates a new file and returns its version. It fails with `StoreError::Exists` when the file exists. `McpStore` calls the MCP `write_file` without `expected_version`.
  - `submit::post(store: &dyn Store, request: &Request) -> Response`, which calls `submit::post_with(store, request, &SystemRunner { bin: None })`.
  - `submit::post_with(store: &dyn Store, request: &Request, runner: &dyn Runner) -> Response`.
  - `submit::review_body(submit: &str) -> Option<String>`.
  - Reply 200: `{ "url": <html_url>, "posted": <submitted_at> }`. Errors are plain text.

- [ ] **Step 1: Write the failing tests in `submit.rs`'s `mod tests`**

Use `FakeStore` with the session `o/stack/main/a`, a temp worktree folder, and a stub `Runner` that records calls and replies from a queue, as `issues.rs` does. The session fixture is `{"flow":"review","stage":"done","round":2,"pr":42,"worktree":<temp dir>}`. `submit.md` is `"**[must-fix]**\nA title\n"`. The target is `/api/submit/o/stack/main/a?round=2`. The gh reply is `{"id":7,"html_url":"https://github.com/o/r/pull/42#pullrequestreview-7","submitted_at":"2026-12-05T18:02:11Z"}`.

```rust
#[test]
fn the_body_starts_with_the_robot_line() {
    assert_eq!(review_body("**[nit]**\nX\n").unwrap(), "🤖 says...\n\n**[nit]**\nX");
}

#[test]
fn the_duplicates_marker_is_dropped_only_on_the_first_line() {
    assert_eq!(review_body("(duplicates removed)\n\nA\n").unwrap(), "🤖 says...\n\nA");
    assert_eq!(review_body("(duplicates removed)\nA").unwrap(), "🤖 says...\n\nA");
    assert_eq!(review_body("A\n\n(duplicates removed)\n").unwrap(), "🤖 says...\n\nA\n\n(duplicates removed)");
}

#[test]
fn a_submit_without_findings_gives_no_body() {
    assert_eq!(review_body(""), None);
    assert_eq!(review_body("  \n\n"), None);
    assert_eq!(review_body("(duplicates removed)\n\n"), None);
    assert_eq!(review_body("(duplicates removed)"), None);
}
```

`posting_runs_gh_api_in_the_worktree_and_records_the_review`:
- The reply is 200 with `{"url":"https://github.com/o/r/pull/42#pullrequestreview-7","posted":"2026-12-05T18:02:11Z"}`.
- `runner.calls()` is one call: the worktree, `gh`, `["api","--method","POST","repos/{owner}/{repo}/pulls/42/reviews","-f","event=COMMENT","-f","body=🤖 says...\n\n**[must-fix]**\nA title"]`.
- `store.file("round-2/submitted.md")` equals:

```
# Submitted: round 2

- pr: 42
- review: 7
- url: https://github.com/o/r/pull/42#pullrequestreview-7
- posted: 2026-12-05T18:02:11Z

## Body

🤖 says...

**[must-fix]**
A title
```

  The file ends right after `A title`, with no newline.

`each_unpostable_round_is_409_without_gh` is a table test. Each row gives a status of 409, a text naming the cause, no runner call and no `submitted.md`:

| Setup | Text contains |
|---|---|
| `flow: build` | `review session` |
| `stage: submit` | `stage submit` |
| target `?round=1` | `latest round 2` |
| no `pr` field | `no PR` |
| no `submit.md` | `no submit.md` |
| `submitted.md` exists | `already posted` |
| `submit.md` is `(duplicates removed)\n\n` | `no findings` |
| `worktree` is a folder that does not exist | `does not exist` |

The remaining tests:
- `a_gh_failure_is_500_and_writes_no_record`: the runner replies `Err("gh: HTTP 422")`. The response is 500 with text `gh: HTTP 422`, and there is no `submitted.md`.
- `a_reply_without_a_url_is_500_and_writes_no_record`: the runner replies `Ok("{\"id\":7}")`. The response is 500, its text starts with `Posted, but could not write submitted.md:`, and there is no `submitted.md`.
- `a_failed_record_write_is_500_with_the_url`: set `FakeStore::create_failure` to `StoreError::Exists(…)`. The text starts with `Posted https://github.com/o/r/pull/42#pullrequestreview-7, but could not write submitted.md:`.
- `a_foreign_origin_is_403`: the header `Origin: http://evil.example` gives 403 and no runner call.
- `a_bad_round_or_session_is_404`: each of `?round=0`, `?round=x`, no query, and an unknown session `o/stack/main/zz` gives 404 with no runner call.

- [ ] **Step 2: Run the tests to verify they fail**

Run: `cargo test -p jam-board-core submit` in `app/`.
Expected: compile errors, since `submit` does not exist yet.

- [ ] **Step 3: Add `Store::create_file` and its implementations**

- In `FakeStore`, add `pub(crate) create_failure: Option<StoreError>`. `create_file` returns it when set. Otherwise it returns `StoreError::Exists` when the path is present, or inserts the path and returns `"v1"`.
- Add `pub(crate) fn file(&self, path: &str) -> Option<String>` to `FakeStore`.
- In `app/core/tests/server.rs` and the `SessionStore` of `commit.rs`, `create_file` is `unreachable!("creates no file")`.

- [ ] **Step 4: Implement `submit.rs`**

- `post_with` checks `same_origin` first, then matches `["", "api", "submit", org, repo, branch, id]`. It reads `round` with `query_field` as a positive `u64`; anything else is 404.
- It holds `static SUBMIT_LOCK: Mutex<()>` for the whole call. On poison, it takes the guard with `PoisonError::into_inner`.
- It reads `session.json` and `round-N/submit.md` with `read_file`. It probes `round-N/submitted.md` with `read_file`: `NotFound` means absent, `Ok` means posted, and any other error goes to `error_response`.
- The checks run in the order of the table in Step 1. Each failure is a 409 whose text names its cause.
- Run `gh` with `runner.run(worktree, "gh", &args)`. `-f` passes `body=…` as a raw string, so a body that starts with `@` is not read as a file.
- Parse the reply as `serde_json::Value`. A missing `id` (u64), `html_url` or `submitted_at` (strings) is an error. The 500 text then follows the spec: `Posted {url}, but could not write submitted.md: {error}`, or `Posted, but could not write submitted.md: {error}` without a URL.
- Build the record with `fn submitted_record(round: u64, pr: u64, review: u64, url: &str, posted: &str, body: &str) -> String`, in the format of Step 1.
- In `api::post`, add `["", "api", "submit", ..] => submit::post(store, request)`.

- [ ] **Step 5: Document the record**

- `claude-plugin/skills/take/state.md`:
  - Under **Layout**, add `submitted.md` below `submit.md` in the tree.
  - Change the sentence about review rounds to: "Its round folders add `submit.md`, the PR comment, and `submitted.md` once Jam Board posts it."
  - Add a `## round-N/submitted.md` section after `## round-N/triage.md`. It holds the format of Step 1 and the spec's three bullets about `review`, `url`, `posted` and the body.
- `README.md` layout block: add `submitted.md                  what Jam Board posted, review sessions only` below `submit.md`.

- [ ] **Step 6: Run the tests to verify they pass**

Run: `just test` and `just check` in `app/`.
Expected: all pass, with no clippy warnings.

### T2: Submit button and `s` key
- source: plan task 2
- status: done
- commit: .@32eae6b

Apply the **Global Constraints** of `plan.md` and its **Review Focus** lines that name this task.

**Files:**
- Modify: `app/core/dashboard/dashboard.html`
- Modify: `app/core/dashboard/dashboard.test.cjs`
- Modify: `README.md` (**Review sessions**), `GLOSSARY.md` (**Jam Board** section), `claude-plugin/skills/review/SKILL.md` (**Done**)

**Interfaces:**
- Consumes: the Task 1 route and its replies.
- Produces:
  - `postableRound(session, files) -> number | null`: returns N when the session holds `flow: review`, `stage: done`, `round: N > 0` and an integer `pr > 0`, and `files` holds `round-N/submit.md` but not `round-N/submitted.md`. Otherwise it returns null.
  - `sessionView.submit`: the N the viewer head offers, or null.
  - `submitRound(session, round) -> Promise<void>`.

- [ ] **Step 1: Write the failing tests**

Build a review session with `{ ...editSession, flow: 'review', category: 'review', stage: 'done', round: 1, pr: 42 }`. Use `fileApi` with `round-1/submit.md`, and a fetcher wrapper that records POST URLs. Follow `a done review opens its comment by default` and `archiveApp`.

- `postableRound covers each condition`: it returns 1 for the session above. It returns null for each of these:
  - `flow: 'build'`
  - `stage: 'submit'`
  - files with `round-1/submitted.md`
  - files without `round-1/submit.md`
  - `pr` missing
- `the viewer head offers Submit for a postable submit.md`: the head matches `data-action="submit" title="Post the comment on PR #42 \(s\)"`. The head has no `data-action="submit"` in two cases:
  - the viewer shows `round-1/report.md`
  - the session is at `round: 2` and the viewer shows `round-1/submit.md`, an older round
- `Submit asks, then posts the round`: the click calls `ask` with `Post round 1's comment on PR #42?`. OK sends one POST to `api/submit/o/r/main/s?round=1`. Cancel sends none.
- `a refused post shows the server reason`: the POST replies 409 `Round 1 was already posted`. `messages` equals `["Could not post round 1's comment: Round 1 was already posted"]`.
- `s posts only while Submit shows`: `press(app, 's')` returns true and asks on `submit.md`. It returns false on `report.md`, and on a build session.
- `a second press while posting sends no second POST`: hold the POST reply open with a pending promise. Press `s` and confirm, then press `s` again. There is one POST, and the head's button is `disabled` until the reply comes.
- `the editor hides Submit`: after `startEditing()`, the head holds no `data-action="submit"`, and `press(app, 's')` sends no POST.
- `the shortcuts list s on a session item`: `shortcutsHtml()` holds `<kbd>s</kbd></dt><dd>Post the round&#39;s comment on the PR` under **Session item**. Match the escaping `escape` produces.

- [ ] **Step 2: Run the tests to verify they fail**

Run: `node --test core/dashboard/dashboard.test.cjs` in `app/`.
Expected: the new tests fail, since `postableRound` is not defined.

- [ ] **Step 3: Implement in `dashboard.html`**

- Add `postableRound` next to `reviewDefaultFile`.
- In `renderSessionContent`, set `sessionView.submit` to N when `editing === null`, `open === round-N/submit.md` and `postableRound` gives N. Otherwise set it to null.
- Append the button to the head: `<button type="button" class="submit" data-action="submit" title="…">Submit</button>`, with `disabled` while `submitting` is true. Style it with `margin-left: auto` in `.viewer-head`.
- `startEditing` redraws the head without the button.
- Register `onViewerHeadClick` on `$('viewer-head')` in `buildWorktreePage`. A click on `[data-action="submit"]` calls `submitRound(session, sessionView.submit)`.
- `submitRound` returns at once while `submitting` is true. It calls `ask`. On OK, it sets `submitting`, redraws the head and POSTs `api/submit/${sessionPath(session)}?round=${round}`.
  - When the reply is not OK, it calls `tell` with `Could not post round ${round}'s comment: ${text || status}`.
  - Last, it clears `submitting` and calls `poll()` to reload the files.
- In `sessionKey`, add `SUBMIT_KEY = 's'`. It returns false when `sessionView.submit` is null. Otherwise it calls `submitRound` and returns true.
- Add the `s` row to the **Session item** section of `SHORTCUTS`.

- [ ] **Step 4: Update the user docs**

- `README.md`, **Review sessions**:
  - Replace "The factory never posts the comment: you copy it from the session and submit it on GitHub yourself." with: "The factory never posts the comment. Jam Board posts it when you click Submit, or press `s`, on the round's `submit.md`. It asks first, then records the post in `round-N/submitted.md`. A round is posted once."
  - Extend "Its Comment node opens `round-N/submit.md`." with the posted note and the `submitted` link.
- `GLOSSARY.md`, **Jam Board** section: add "**Submit**: The Jam Board action that posts a review round's PR comment on GitHub as a comment review. It records the post in `round-N/submitted.md`."
- `claude-plugin/skills/review/SKILL.md`, **Done**: add "Tell me to post the comment with Submit on Jam Board." before the line about running `/jam:review` again.

- [ ] **Step 5: Run the tests to verify they pass**

Run: `just test` and `just check` in `app/`.
Expected: all pass.

### T3: Show a posted round
- source: plan task 3
- status: done
- commit: .@f4ad6e9

Apply the **Global Constraints** of `plan.md` and its **Review Focus** lines that name this task.

**Files:**
- Modify: `app/core/dashboard/dashboard.html`
- Modify: `app/core/dashboard/dashboard.test.cjs`

**Interfaces:**
- Consumes: `round-N/submitted.md` (Task 1 format), `sessionView`, `renderSessionContent` (Task 2).
- Produces:
  - `parseSubmitted(text) -> { url: string | null, posted: string | null }`.
  - `loadSubmitted(dir, files) -> Promise<{ [round]: { url, posted } }>`.
  - `localTime(date) -> string`, also used by the strip's `started` fact.

- [ ] **Step 1: Write the failing tests**

- `parseSubmitted reads the url and the posted time`:
  - The record from Task 1 gives `{ url: 'https://github.com/o/r/pull/42#pullrequestreview-7', posted: '2026-12-05T18:02:11Z' }`.
  - A `- url:` line under `## Body` is ignored.
  - Missing lines give null.
- `a posted round shows its time and link in the head`: open `round-1/submit.md` with `round-1/submitted.md` present. The head holds `posted ${localTime(new Date('2026-12-05T18:02:11Z'))} · ` and `<a href="https://github.com/o/r/pull/42#pullrequestreview-7" target="_blank" rel="noopener">on GitHub</a>`, and no `data-action="submit"`.
- `a url that is not https shows no link`: with `- url: javascript:alert(1)`, the head shows `posted …` and no `<a`.
- `the Comment node of a posted round shows the note and the submitted link`: `buildNodes` gives the comment node a `submitted` link to `round-1/submitted.md` whenever the file is listed. After a render, the timeline card holds `posted {time}`. Clicking the `submitted` link selects the Comment node and shows `submitted.md`.
- `a round without submitted.md has no note or link`.

- [ ] **Step 2: Run the tests to verify they fail**

Run: `node --test core/dashboard/dashboard.test.cjs` in `app/`.
Expected: the new tests fail.

- [ ] **Step 3: Implement in `dashboard.html`**

- `parseSubmitted` reads the `- url:` and `- posted:` lines before the `## Body` line.
- `loadSubmitted` follows `loadOutcomes`, matching `^round-(\d+)\/submitted\.md$`.
- In `reviewFlowNodes`, the comment node gets `links = existingLinks(files, [{ label: 'submitted', path: 'round-N/submitted.md' }])`.
- `renderSessionContent` loads `submitted` with the other files, before the `seq` check. It sets each comment node's `note` to `posted ${localTime(new Date(posted))}` when that round has a valid `posted`. It leaves the note alone on a blocked node.
- When the open file is `round-N/submit.md` and `submitted[N]` exists, the head shows the posted span in place of the button. The `<a>` appears only when `url` starts with `https://`, escaped with `escape`.
- Extract `localTime(date)` from `sessionStripHtml` and use it in both places.

- [ ] **Step 4: Run the tests to verify they pass**

Run: `just test` and `just check` in `app/`.
Expected: all pass.

### T4: A post whose record fails can be posted again
- source: round 1 F3
- status: done
- commit: .@bd55cbe

**Problem:** When `gh` posts the review but `create_file` fails, or gh's reply lacks `id`, `html_url` or `submitted_at`, no `submitted.md` exists. `postable` checks only that file, so the server posts the round again. The board tells the user "Could not post round N's comment: Posted <url>, ...". It then shows Submit again, because `postableRound` also checks only for `submitted.md`. A second click puts a second public review on the coworker's PR. This breaks "A round is posted once" (`README.md`, **Review sessions**). The existing test `a_failed_record_write_is_500_with_the_url` checks only the first reply.

**Location:** `app/core/src/server/submit.rs:219` (`record`), `submit.rs:167` (`postable`), `app/core/dashboard/dashboard.html:4396` (`submitRound`), `dashboard.html:3612` (`postableRound`).

**Suggested fix:**
- Keep an in-memory set of posted (session, round) pairs under `SUBMIT_LOCK`. Add the pair as soon as `gh` succeeds. Refuse a round in the set with a 409, even when `submitted.md` is missing.
- On the board, show a reply that starts with "Posted" as a partial success, without the "Could not post" prefix.
- Add a server test: post once with `create_failure` set, then clear it and post again. Assert one `gh` call and a 409 on the second post.
- Add a dashboard test: a 500 reply that starts with `Posted ` shows a message without `Could not post`.

### T5: No test covers the lock that stops two posts at once
- source: round 1 F2
- status: done
- commit: .@dcab7ad

**Problem:** `SUBMIT_LOCK` is the only guard that keeps two requests from both passing the `submitted.md` check and both running `gh`. The server serves each connection on its own thread (`app/core/src/server/mod.rs:174`), so two windows, or a click and `s`, can run `post_with` at once. No test runs two posts at once. A mutation that inserts `drop(_lock);` right after the `postable(...)` match, and another that deletes the lock line, both leave all `server::submit` tests passing.

**Location:** `app/core/src/server/submit.rs:79`.

**Suggested fix:** Add a test with a runner that blocks inside `gh`. Start the first post on a thread and wait until it is inside the runner. Then start a second post on another thread and release the first. Assert that `gh` ran once and that the second reply is 409 "already posted". The test must fail when the lock is released before the `gh` call, and when it is removed.
