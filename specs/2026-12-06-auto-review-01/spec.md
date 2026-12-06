# Spec: submit a review round from the board

## Problem

A review session writes its PR comment to `round-N/submit.md`. To post it, the user copies the file and pastes it on GitHub. Jam Board should post it with one click, and record what it posted. Spec 06 reads that record to tell our findings apart from other reviewers' findings.

## Change

### Which round the board can post

Round N of a session can be posted when all of these hold:

- `session.json` holds `flow: review`, `stage: done` and `round: N`. Only the latest round can be posted.
- `round-N/submit.md` exists.
- `round-N/submitted.md` does not exist.

Once posted, a round can never be posted again from the board.

### The server route

A new module, `app/core/src/server/submit.rs`, answers `POST /api/submit/{org}/{repo}/{branch}/{id}?round=N`. `api::post` routes to it. It replies 403 when the request is not from the same origin (`same_origin`). It runs `gh` through `prs::Runner`, so tests can stub it.

1. It holds one server-wide lock for the whole call. Two requests never post the same round twice.
2. It reads `session.json` and checks the conditions above. When one fails, it replies 409 with the reason as plain text. A bad name, a missing `round` field or a missing session is 404.
3. It replies 409 when the session's `worktree` folder does not exist.
4. It reads `round-N/submit.md`. When the first line is exactly `(duplicates removed)`, it drops that line and the blank line after it. It trims the rest. When nothing is left, it replies 409.
5. The body is the line `🤖 says...`, a blank line, then that text.
6. It runs this command in the session's `worktree`, with the `pr` of `session.json`:

   ```
   gh api --method POST repos/{owner}/{repo}/pulls/{pr}/reviews -f event=COMMENT -f body=<body>
   ```

   `gh` fills `{owner}` and `{repo}` from the worktree's repository. The review is a plain comment: it neither approves nor requests changes.
7. When `gh` fails, it replies 500 with gh's error and writes nothing.
8. It reads `id`, `html_url` and `submitted_at` from gh's JSON reply, and creates `round-N/submitted.md` through the store. When the reply lacks a field or the write fails, it replies 500 with `Posted {url}, but could not write submitted.md: {error}`. It leaves out `{url}` when the reply has none.
9. It replies 200 with `{ "url": html_url, "posted": submitted_at }`.

### `round-N/submitted.md`

```markdown
# Submitted: round 2

- pr: 42
- review: 2468013579
- url: https://github.com/org/repo/pull/42#pullrequestreview-2468013579
- posted: 2026-12-05T18:02:11Z

## Body

🤖 says...

**[must-fix]**
...
```

- `review` is the review's `id`, `url` its `html_url` and `posted` its `submitted_at`.
- The body is everything after the `## Body` line and one blank line, to the end of the file. It is the posted body, byte for byte.
- The board writes the file once. Nothing changes it after.

`claude-plugin/skills/take/state.md` lists the file in **Layout** and gives this format.

### The Submit button

- The viewer head (`viewerHeadHtml`) shows a Submit button at its right while the viewer shows `round-N/submit.md` of a round that can be posted. Its title is `Post the comment on PR #{pr} (s)`.
- The button hides while the editor is open.
- A click opens the modal `Post round {N}'s comment on PR #{pr}?` with OK and Cancel (`ask`).
- On OK, the board posts to the route. The button is disabled until the reply comes.
- On an error, the board shows the reply's text in the modal (`tell`).
- On success, the board loads the session's files again.

### The `s` key

- `s` on a session item does what the button does, but only while the button shows. Otherwise it does nothing (`sessionKey` returns false).
- The shortcuts help lists `s`, "Post the round's comment on the PR", in the **Session item** section.

### A posted round

The board reads `round-N/submitted.md` for its `url` and `posted` fields, as `loadOutcomes` reads `triage.md`.

- When the viewer shows `round-N/submit.md` and `round-N/submitted.md` exists, the viewer head shows `posted {time} · on GitHub` in place of the button. `on GitHub` links to the `url`, with `target="_blank"`, as the PR link of the GitHub view does.
- The round's Comment node gets the note `posted {time}` and a `submitted` link that opens `round-N/submitted.md`.
- `{time}` is `posted` in local time, in the format of the session strip's `started` fact, such as `5 Dec 2026, 18:02`.
- The session's stage stays `done`. The board writes nothing to `session.json` or `runs.jsonl`.

### Docs

- `README.md`, **Review sessions**: the board posts the comment when you click Submit, in place of "you copy it from the session and submit it on GitHub yourself". The layout lists `submitted.md`. The section names the `s` key.
- `claude-plugin/skills/review/SKILL.md`, **Done**: tells the user to post the comment with Submit on Jam Board. The skill itself still never posts.
- `GLOSSARY.md`: adds **Submit**: the Jam Board action that posts a review round's PR comment on GitHub as a comment review, and records it in `round-N/submitted.md`.

## How to check

- `just test` and `just check` in `app/` pass.
- Rust tests in `submit.rs`, with a stub runner and the fake store:
  - The body starts with `🤖 says...` and a blank line, then `submit.md`.
  - A first line `(duplicates removed)` and its blank line are dropped. The same line further down stays.
  - `gh` runs in the worktree with `api --method POST repos/{owner}/{repo}/pulls/42/reviews -f event=COMMENT -f body=…`.
  - `submitted.md` holds the `pr`, `review`, `url`, `posted` and the body, as the format says.
  - The reply is 200 with `url` and `posted`.
  - The route replies 409 for each of the following, and runs no `gh`:
    - a build session
    - a stage other than `done`
    - a round other than the session's
    - no `submit.md`
    - an existing `submitted.md`
    - a body left empty
    - a missing worktree
  - A `gh` failure replies 500 with its error and writes no `submitted.md`.
  - A foreign origin is 403.
- Dashboard tests:
  - The viewer head shows Submit only for `submit.md` of a round that can be posted.
  - It shows no Submit on a build session, an older round, a stage other than `done`, or a posted round.
  - A click, then OK, sends `POST /api/submit/…?round=N`. Cancel sends nothing.
  - `s` does the same while the button shows, and nothing otherwise.
  - The button hides while the editor is open.
  - A posted round shows `posted {time} · on GitHub` in the head, and the note and `submitted` link on its Comment node.
  - The shortcuts dialog lists `s`.

## Assumptions

- The board posts with `gh api` instead of `gh pr review`. `gh pr review` prints no review id or URL, and the record needs both. The review it makes is the same.
- The body goes in a `-f` argument, so the server writes no temp file. GitHub caps a review body at 65,536 characters. A longer body fails in `gh`, and the board shows the error.
- Only the latest round of a done session can be posted. An older round is stale once a new round starts.
- The board posts `submit.md` as it is on disk. Edits saved in the board's editor are part of it.
- The robot is the 🤖 character, not the `:robot:` shortcode.
- `submitted.md` records the review id for spec 06. Spec 06 can then match our review among the PR's reviews by id.
