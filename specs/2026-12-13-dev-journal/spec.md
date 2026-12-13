# Spec: dev journal

## Problem

Factory sessions leave no record I can read later as a log of my work. I want two daily journals per org, readable in Obsidian and similar tools:

- the **agent journal**: one block per session, with the request, a summary of our discussions, the deferred issues and the related GitHub links.
- the **dev journal**: one short line per finished session.

Several sessions of one org may write to the same day's files at once.

The journal lives inside the factory root. I open the root as an Obsidian vault, read the day's journal, and follow its links to the sessions' files.

## Scope

- Build, vibe and review sessions write to the journal. Walks and lessons do not.
- Only factory skills write to it. A `/jam:journal` command for plain conversations is out of scope.
- Jam Board as a reader of the journal and the session files is out of scope. The layout keeps that door open.

## Location

- Files live at `{root}/{org}/_journal/{YYYY-MM}/{YYYY-MM-DD}-{org}-agent.md` and `{YYYY-MM-DD}-{org}-dev.md`. `{root}` is the factory root, from `root` in `~/.jam-factory/config.json`.
- The `_` prefix keeps the folder apart from the repo folders of the org, which sit next to it.
- Dates and times use the local time zone of the machine that runs the MCP, as the spec folder date does.
- The MCP creates both files of a day together, the first time either one is written.

## File format

All links are standard Markdown links with paths relative to the file, never `[[wikilinks]]`. A link to a heading uses the heading text with spaces encoded as `%20`, as Obsidian expects.

### Header

Each file starts with a title and a nav line:

```markdown
# acme · agent journal · 2026-12-13

<!-- jam:nav -->[← 2026-12-12](../2026-12/2026-12-12-acme-agent.md) · [dev journal](2026-12-13-acme-dev.md)
```

- The previous link points to the most recent earlier day of the same org and journal kind, which may be in an earlier month folder. It is left out when no earlier day exists.
- When the MCP creates a new day, it adds a `[{date} →](…)` next link to the nav line of the previous day's file of the same kind.
- The dev file's nav line links to the agent file of the same day the same way.

### Agent block

```markdown
<!-- jam:entry session-20261213-0931-ce1d6b0 -->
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

[Create issue](https://github.com/acme/foo/issues/new?title=…&body=…)

---
<!-- jam:end -->
```

- The heading is `## {repo} · {branch} · {title}`. A review's title is `Review of {owner/name}#{pr}`. The heading is set when the block opens and never changes.
- The type is `build`, `vibe` or `review`. The start time is `HH:MM`.
- The `session` line links to the session's files, with paths relative to the journal file. A build links to `spec.md`, or to `request.md` while it has no spec. A vibe or review links to `request.md`. Then each round's `report.md`, as `round {N}`. The MCP rebuilds the line from the session's files on each write. The session id shows only in the link targets, never in the rendered text.
- The `links` line lists each GitHub issue and PR once, as `{owner/name}#{n}`. It is left out while there is none.
- The `dev entry` line appears once the dev entry exists. It links to the dev file of the entry's day and shows the entry's time. A later dev entry replaces the link.
- The paragraph under the meta lines is the request in one or two sentences.
- **Discussion** and **Deferred** appear only when they hold something.
- The block ends with a blank line, a `---` rule and the end marker.
- The markers are HTML comments, which Obsidian's reading view, GitHub and VS Code preview do not show. Text outside the markers is never touched.

### Deferred issues

- **Deferred** is rebuilt from the session's `deferred.md` on each refresh. Entries fixed or dismissed since then drop out.
- Each entry shows its title, its problem, its location and its suggested fix, as `deferred.md` states them.
- An entry whose `issue` is a URL shows `Issue: [{owner/name}#{n}]({url})` instead of the create link.
- Otherwise, `[Create issue]` opens `https://github.com/{github}/issues/new` with `title` and `body` URL-encoded. `{github}` is the repo's `github` name from `repos`. The body holds a `## Problem` section with the problem, then the location and the suggested fix.
- The MCP cuts the body so the whole URL stays under 8000 bytes, and ends a cut body with `…`.

### Continuation stub

When a write to a block happens on a later day than the block's day, the MCP adds a stub block to that day's agent journal, once per day:

```markdown
<!-- jam:stub session-20261213-0931-ce1d6b0 -->
- foo · rate-limit · Add per-tenant rate limiting, continued → [2026-12-13](../2026-12/2026-12-13-acme-agent.md#foo%20·%20rate-limit%20·%20Add%20per-tenant%20rate%20limiting)
<!-- jam:end -->
```

The content of the session stays in the block of its start day.

### Dev entry

```markdown
- 16:40 · **foo** `rate-limit` · Added per-tenant rate limiting. [acme/foo#42](https://github.com/acme/foo/pull/42) · [agent log](2026-12-13-acme-agent.md#foo%20·%20rate-limit%20·%20Add%20per-tenant%20rate%20limiting) <!-- jam:dev session-20261213-0931-ce1d6b0 -->
```

- One line per session, in the dev file of the day it is written. A later write of the same session's entry on the same day replaces the line. On a later day, the old line stays and a new line goes to the new day.
- The `agent log` link points to the session's block heading, on its start day.
- Writing the dev entry also sets the block's `dev entry` line.

## MCP tools

Two new tools on the existing `jam-factory` MCP. Both name the session with `org`, `repo`, `branch` and `session`, as the other tools do. Both fail with `not_found` when the session does not exist.

### `journal_agent`

Opens the session's agent block or updates it. Optional fields:

- `title`: the block's title, and `request`: the request in one or two sentences. They apply only when the block opens. A write that opens a block without a `title` uses the branch as the title.
- `links`: GitHub issue or PR URLs. Each is added to the `links` line once.
- `discussion`: bullets, appended to **Discussion**.
- `deferred`: when `true`, rebuilds **Deferred** from the session's `deferred.md`. A missing `deferred.md` empties it.

The type comes from the session's `flow`: `build`, `vibe` or `review`. On the first write, the MCP sets `journalDay` in `session.json` to the block's day. Later writes find the block through it.

### `journal_dev`

Writes the session's dev entry. Fields: `summary`, one sentence, and optional `links` as in `journal_agent`. It opens the agent block first when the session has none.

### Rules

- Each write takes a lock on the org folder of the journal, since one write may touch several files. It writes each file to a temp file and renames it over the old one.
- A block or line is found by its marker. A file with a broken marker, such as a start marker with no end marker, fails the write with `bad_journal` and changes nothing.
- A bad `root` fails the write with `bad_config`.
- The MCP's access table gains `{root}/{org}/_journal/`: read and write.

## Write points

| When | Skill | Call |
|---|---|---|
| A build, vibe or review session starts | `/jam:take`, `/jam:just-vibe`, `/jam:review`, `/jam:review --fix`, `/jam:feedback` | `journal_agent` with `title`, `request` and the known issue and PR links. |
| The spec is approved after a brainstorm | `/jam:take`, `/jam:resume` | `journal_agent` with `discussion`: the decisions and their reasons. |
| Triage ends | `/jam:take`, `/jam:resume`, `/jam:review --fix`, `/jam:feedback` | `journal_agent` with `deferred: true`. Adds `discussion` bullets for the findings I decided in interactive triage. |
| A review round ends | `/jam:review` | `journal_agent` with a `discussion` bullet: the round and its finding count. Then `journal_dev`, such as "Reviewed acme/bar#17, 3 findings" or "Reviewed acme/bar#17, no findings". |
| The session finishes | `/jam:finalize-session` | `journal_agent` with `deferred: true` after the deferred walk, and `discussion` bullets for what we discussed in the walk. Then `journal_dev` with a one-sentence summary and the PR or issue links. |

- A skill that discusses something with me outside these points may add `discussion` bullets at the next write point.
- A failed journal write never stops a session. The skill tells me the error in one line and goes on.

## Documentation

- README: the journal layout, opening the factory root as an Obsidian vault, the access table and the files section.
- `skills/take/state.md`: `journalDay` and the two tools.
- `GLOSSARY.md`: **Dev journal**, **Agent journal**, **Journal block** and **Continuation stub**.

## Testing

Rust tests for the journal module and the tools:

- file paths and month folders under the default and a configured `root`
- opening a block, updating each field, and the refusal of a broken marker
- the `session` line: spec or request, rounds added as their reports appear, paths that resolve to the session's files
- the nav line: previous link across months, next link added to the previous day, the cross link
- the continuation stub on a later day, once per day
- dev entries: replace on the same day, new line on a later day, the block's `dev entry` line
- the deferred rebuild: create link URL encoding, the 8000-byte cut, an issued entry
- two threads writing two sessions to the same day: both blocks survive

## Assumptions

- The skill changes go to all four plugins: Claude, Codex, Gemini and Antigravity.
- A session started before this change has no `journalDay`. Its first journal write opens a block on that day.
