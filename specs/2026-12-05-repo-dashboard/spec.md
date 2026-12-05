# Repo dashboard as the Jam Board main page

## Problem

The main page of Jam Board has three header tabs: GitHub (github.com/pulls in a GitHub view), Sessions and Terminals. None of them gives an overview of the configured repos. Replace the three tabs with a dashboard of repo tiles, one per main checkout in `repos` of `~/.jam-factory/config.json`.

## Goal

`#/` shows the repo dashboard, in the app and in a browser. Each tile summarizes one repo and leads to its PRs page. While the dashboard shows, the GitHub data of each repo refreshes every 5 minutes, one repo at a time.

## GitHub data

Both values come from the GitHub API through `gh`. No page scraping.

- **Name**: `repository.name` from GraphQL. It follows renames.
- **Version**: `latestRelease.tagName`. When the repo has no release, the newest tag by commit date: `refs(refPrefix: "refs/tags/", first: 1, orderBy: {field: TAG_COMMIT_DATE, direction: DESC})`. Otherwise null.
- **PR count**: the length of the list `gh pr list` gives through the existing PR list code (`prs.rs`), which drops bot PRs. The count matches the PRs page, and the call fills the PRs page cache.

### Server route

- `GET /api/repos/github?path={main}` runs, in the main checkout `{main}`:
  1. one `gh api graphql` query for the name, the latest release tag and the newest tag; gh picks the repo from the checkout, as `gh pr list` does;
  2. `gh pr list`, as `GET /api/prs` does, and stores the list in the PR cache.
- It replies `{ "name": string|null, "version": string|null, "prs": integer|null, "error": string|null, "fetchedAt": "<UTC ISO-8601>" }` and caches the reply per main checkout.
- When one call fails, the reply keeps that part's last cached value (or null) and sets `error` to the failure. `fetchedAt` is the time of this attempt.
- `GET /api/repos/github/cached?path={main}` returns the cached reply, or `null` before the first fetch. It never runs `gh`.
- A path that is not a configured main checkout gets `404` on both routes.

## Dashboard page

### Routes and header

- `#/` is the dashboard route in the app and in a browser.
- Remove the home view (GitHub view of github.com/pulls), the Sessions page, the Terminals page, their routes (`#/sessions`, `#/terminals`) and their code. Remove the org filter with the Sessions page.
- Remove the Tauri `View::Home` GitHub view and its tests.
- Remove the header tabs. The "Jam Board" title links to `#/`. The red terminal ⚠ alert, shown while a tab needs attention, sits next to the title.
- The status, font size controls, problems list and footer stay.
- After a worktree removal, the board goes to the dashboard where it went to the home page before.

### Tiles

The tiles sit in a responsive grid, in the order of `repos` in the config. Each tile shows:

- **Title**: the GitHub name, or the config repo name until the GitHub data loads.
- **Subtitle**: the config `org/repo` key.
- **Version**: the version, or nothing when null.
- **PRs**: the PR count.
- **Worktrees**: the count of linked worktrees of the main checkout.
- **Sessions**: the count of live sessions whose stage is not `done`, in the main checkout or its linked worktrees. The session mark of commit `b3113d9` precedes it, colored by the most urgent of those sessions: blocked, waiting, then ongoing.
- **Terminals**: the count of terminal tabs in the main checkout or its linked worktrees. The terminal mark precedes it, colored by the most urgent tab state: attention, busy, then idle.
- **Refresh button**: refreshes the repo's GitHub data at once.
- **`+` button**: runs `createWorktree` on the main checkout, as the `+` button of the PRs page card does.
- **Refreshing state**: "refreshing…" while the repo's refresh runs.
- **Error**: the GitHub `error`, beside the last good values.

A repo with a git or config error (`repo.error`) shows that error, has no buttons and is never refreshed. A config-level error, or an empty `repos`, shows its message on the page.

Worktree, session and terminal counts come from the existing 2-second poll. They need no GitHub call.

### Clicks

- A click on a tile opens the PRs page of its main checkout.
- ⌘-click in the app opens that PRs page in its own window. In a browser, ⌘-click acts as a plain click.
- Clicks on the buttons do not navigate.

### Refresh schedule

- On entering the dashboard, it loads the cached reply of each repo it has no data for.
- A repo is due when its `fetchedAt` is missing or older than 5 minutes.
- At most one scheduled refresh runs at a time. The next one starts at least 3 seconds after the previous one ends. Due repos go in config order.
- The schedule runs only while the dashboard route shows and the document is visible.
- The refresh button refreshes its repo at once, outside the gap, unless that repo's refresh already runs.

## Docs

- `GLOSSARY.md`: drop **Header tabs**, **Sessions page** and **Terminals page**. Redefine **Home page** (main page) as the page of repo tiles. Add **Repo tile**. Update **GitHub view** and any entry that names the home view or the header tabs.
- `README.md`: replace the GitHub tab text with the dashboard, and fix "returns to the GitHub tab".
- The shortcuts help drops the Sessions and Terminals page entries.

## Testing

- Rust (`core`): the new route with a stub runner: release tag, tag fallback, no version, PR count without bots, PR cache filled, cached route, a failed call keeps the last values, `404` for an unconfigured path.
- Rust (`core/src/server/dashboard.rs`): update the header and API tests; drop the org filter and tab tests.
- Rust (`src-tauri`): tests without `View::Home`.
- JS (`dashboard.test.cjs`): tiles in config order with each field, the counts and mark colors, click and ⌘-click, the buttons, the error tile, and the scheduler: one refresh in flight, the 3-second gap, the 5-minute due time, no refresh off the dashboard or while hidden, and the refresh button.
- `just test` and `just check` in `app/` pass.

## Assumptions

- No arrow-key selection of tiles in this change.
- Removed routes (`#/sessions`, `#/terminals`) are not redirected.
