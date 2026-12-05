# Tasks: session-20261205-0812-07f7df6

### T1: Server route for the GitHub data of a repo
- source: plan task 1
- status: done
- commit: .@b8a14d8

Read `plan.md` section `### Task 1: Server route for the GitHub data of a repo`, plus its Global Constraints and Review Focus, and `spec.md`. Implement it exactly.

Summary: create `app/core/src/server/repo_github.rs` serving `GET /api/repos/github?path=` (runs `gh api graphql` for name, latest release tag and newest tag, then `gh pr list` through a new `prs::list_prs` that fills the shared PR cache) and `GET /api/repos/github/cached?path=`. Reply `{name, version, prs, error, fetchedAt}`; a failed call keeps that part's last cached value and sets `error`; unconfigured path → 404. Tests with a stub runner as listed in the plan.

### T2: Dashboard page of repo tiles
- source: plan task 2
- status: done
- commit: .@38cdbdb

Read `plan.md` section `### Task 2: Dashboard page of repo tiles`, plus its Global Constraints and Review Focus, and `spec.md`. Implement it exactly.

Summary: in `app/core/dashboard/dashboard.html`, remove the home GitHub view, the Sessions page, the Terminals page, the header tabs and the org filter. Add the `'dashboard'` route at `#/` with repo tiles in config order (GitHub name, `org/repo` key, version, PR/worktree/session/terminal counts with session and terminal marks, refresh and `+` buttons, error tile), click → PRs page, ⌘-click in the app → its own window. Header title links to `#/` with the terminal alert next to it. Update `dashboard.test.cjs`, the tests in `app/core/src/server/dashboard.rs`, `GLOSSARY.md` and `README.md`.

### T3: Refresh schedule
- source: plan task 3
- status: done
- commit: .@04ff510

Read `plan.md` section `### Task 3: Refresh schedule`, plus its Global Constraints and Review Focus, and `spec.md`. Implement it exactly.

Summary: add `REPO_REFRESH_MS` (5 min), `REPO_REFRESH_GAP_MS` (3 s), `nextDueRepo(repos, now)` and `tickRepoRefresh(now)` to the dashboard; `poll` calls the tick. One scheduled refresh at a time, 3 s gap, config order, skip error repos, only on the visible dashboard. The refresh button bypasses the gap but not a running refresh of the same repo. JS tests as listed in the plan.

### T4: Remove the Tauri Home view
- source: plan task 4
- status: done
- commit: .@95fc04d

Read `plan.md` section `### Task 4: Remove the Tauri Home view`, and `spec.md`. Implement it exactly.

Summary: in `app/src-tauri/src/github_view.rs`, remove `View::Home`, `other()` and the code that only served the Home view; update the tests and add `home_is_not_a_view`.

### T5: The removed Sessions page leaves dead card actions
- source: round 1 F1
- status: done
- commit: .@d1da0a6

Problem: removing the Sessions page left unreachable code. `onCardAction` (app/core/dashboard/dashboard.html:2132) is the only caller of `runAction` (dashboard.html:5338), and `#session-card` renders only `STRIP_ACTIONS`, the archive button. So five `CARD_ACTIONS` entries (dashboard.html:1288 (1288-1295)), the `worktree`, `lazygit` and `openTool` branches of `runAction`, and `goToWorktree` (dashboard.html:5346) never run. `.row .body` (dashboard.html:214) keeps a 3-column grid and anchor styles that only the removed session rows used; both remaining row kinds override that grid.

Location: app/core/dashboard/dashboard.html:1288

Suggested fix: define `STRIP_ACTIONS` with the archive entry alone. Call `archiveSession` from `onCardAction`. Delete `CARD_ACTIONS`, `runAction` and `goToWorktree`. Trim `.row .body` to the rules the PR and wip rows use. Update app/core/dashboard/dashboard.test.cjs:1117, which reads `CARD_ACTIONS`, and the Rust test `session_strip_holds_the_archive_action` in app/core/src/server/dashboard.rs, which asserts `const STRIP_ACTIONS = CARD_ACTIONS.filter(...)`. Check that no other code still uses a deleted name (`ACTION_ICONS` entries stay if other action lists use them).

### T6: A failed refresh after a server restart wipes the tile's values
- source: round 1 F2
- status: done
- commit: .@523c36d

Problem: `refreshRepoGithub` (app/core/dashboard/dashboard.html:1926 (1926-1943)) replaces the tile's data with the server reply. The server keeps the last values only in memory (app/core/src/server/repo_github.rs:163). After `jam-factory-server` restarts, a failed `gh` call returns `{name: null, version: null, prs: null, error}`, and the tile drops the name, version and PR count it showed. The function's own comment says a failed fetch keeps the shown values.

Location: app/core/dashboard/dashboard.html:1940

Suggested fix: when the reply has an error, keep each shown value whose reply field is null (`name: reply.name ?? shown.name`, and the same for `version` and `prs`). Add a JS test: a tile shows `akka-javasdk`, `v3.4.1`, `3 PRs`; a refresh returns `{name: null, version: null, prs: null, error: 'gh: offline'}`; the tile still shows the three values beside `gh: offline`.

### T7: An error tile still opens the PRs page
- source: round 1 F3
- status: done
- commit: .@b9c2e20

Problem: `onDashboardClick` (app/core/dashboard/dashboard.html:2608 (2608-2620)) never checks `repo.error`. A click on an error tile opens the PRs page of the broken checkout, and Cmd-click in the app opens it in a window; that page runs `gh pr list` in the broken folder. The spec says such a repo offers no actions. The `.repo-tile` rules (dashboard.html:157, dashboard.html:168) also give error tiles the pointer cursor and the hover border.

Location: app/core/dashboard/dashboard.html:2608

Suggested fix: in `onDashboardClick`, return when `findRepo(path)?.error !== null`. Give error tiles a class with no pointer cursor and no hover border. Add a JS test that clicks and Cmd-clicks the broken tile and asserts the hash stays `#/` and no window opens.
