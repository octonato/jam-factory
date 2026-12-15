# Tasks: session-20261215-1810-40e3ad0

### T1: `prPollMinutes` config field
- source: plan task 1
- status: done
- commit: .@c747d54

Global constraints: only the server calls GitHub. `prPollMinutes` is an integer, default 5, zero or negative turns polling off. No new crate dependencies. The workspace checks are `just build` in `app/`, and each task leaves it green. Crates: `jam-factory-store`, `jam-board-core`, `jam-board` (TUI). New files start with the license header of `app/header.txt`. The spec is `spec.md` of this session (read it with the `jam-factory` `read_file` tool).

**Files:**
- Modify: `app/store/src/root.rs`
- Modify: `app/core/src/server/repos.rs`
- Modify: `README.md` (the `repos` field list near line 200 and the config line near line 655)

**Interfaces:**
- Produces: `RepoEntry::pr_poll_minutes: Option<i64>` in `app/store/src/root.rs`.
- Produces: `RepoList::poll_intervals(&self) -> Result<BTreeMap<PathBuf, Option<Duration>>, String>` in `app/core/src/server/repos.rs`. Key: main checkout path. Value: `None` when polling is off, else the interval. Default trait body: every path of `paths()` with `Some(DEFAULT_POLL)`.
- Produces: `pub const DEFAULT_POLL: Duration = Duration::from_secs(5 * 60);` in `repos.rs`.
- Produces: `RepoList::pr_news_file(&self) -> Option<PathBuf>`, default `None`. `ConfigRepos` gives `home/.jam-factory/pr-news.json`, like `watches_file`.

- [ ] **Step 1: Write the failing tests** in `root.rs`: `pr_poll_minutes_reads_an_integer` (`"prPollMinutes": 10` gives `Some(10)`), `pr_poll_minutes_defaults_to_none`, `pr_poll_minutes_reads_zero_and_negatives` (`0` and `-1`), `pr_poll_minutes_of_another_type_is_an_error` (`"10"` and `2.5` fail, reason mentions `prPollMinutes`). In `repos.rs`: `poll_intervals_map_minutes_to_durations` with a temp config holding `10`, absent, `0` and `-3`: gives `Some(600 s)`, `Some(DEFAULT_POLL)`, `None`, `None`.
- [ ] **Step 2: Run** `cargo test -p jam-factory-store pr_poll_minutes` and `cargo test -p jam-board-core poll_intervals`. Expected: FAIL to compile.
- [ ] **Step 3: Implement.** Add `#[serde(rename = "prPollMinutes")] pr_poll_minutes: Option<i64>` to `RepoConfig`, carry it into `RepoEntry`. Implement `poll_intervals` and `pr_news_file` on `ConfigRepos`.
- [ ] **Step 4: Document** `prPollMinutes` in the README field list: "the minutes between two background PR polls of the repo, 5 by default. Zero or a negative value turns polling off." Add `"prPollMinutes": <minutes>` to the config line.
- [ ] **Step 5: Run** `just build` in `app/`. Expected: PASS.

### T2: New PR record and its API
- source: plan task 2
- status: done
- commit: .@4bb284c

Global constraints: only the server calls GitHub. New PRs persist in `~/.jam-factory/pr-news.json`. The configured `githubUser`'s own PRs never become new. No new crate dependencies. Inject the runner in server tests. The workspace checks are `just build` in `app/`, and each task leaves it green. Crates: `jam-factory-store`, `jam-board-core`, `jam-board` (TUI). New files start with the license header of `app/header.txt`. The spec is `spec.md` of this session (read it with the `jam-factory` `read_file` tool).

Earlier task T1 added `RepoList::pr_news_file() -> Option<PathBuf>` and `RepoList::poll_intervals()` in `app/core/src/server/repos.rs`.

**Files:**
- Create: `app/core/src/server/pr_news.rs`
- Modify: `app/core/src/server/mod.rs` (module, load at start)
- Modify: `app/core/src/server/prs.rs` (`PrCache`, `list_prs`, route `POST /api/prs/seen`)
- Modify: `app/core/src/server/watch.rs` (`get` adds `newPrs`)
- Modify: `app/core/src/server/api.rs` only if the `POST /api/prs/seen` route needs it
- Test: unit tests in `pr_news.rs`, `prs.rs`, `watch.rs`; `app/core/tests/server.rs` for the routes

**Interfaces:**
- Produces in `pr_news.rs`:
  - `pub struct PrNews` with `pub fn load(file: Option<PathBuf>) -> PrNews` (missing, unreadable or invalid file gives an empty record).
  - `pub fn record(&self, main: &str, prs: &[Pr], user: Option<&str>)`: with no seen set for `main`, stores every number as seen and marks nothing. Otherwise adds unseen numbers whose `author` differs from `user` to the new set, adds every number to the seen set, and drops new numbers that are no longer listed. Writes the file when the record changes.
  - `pub fn new_prs(&self) -> Vec<NewPrs>`, one entry per main with a non-empty new set, numbers ascending.
  - `pub fn mark_seen(&self, main: &str)`: empties the new set of `main` and writes the file.
  - `#[derive(Serialize)] pub struct NewPrs { pub repo: String, pub numbers: Vec<u64> }`.
  - File format: `{ "repos": { "<main>": { "seen": [..], "new": [..] } } }`.
- Produces in `prs.rs`:
  - `PrCache` owns a `PrNews` and the time of each main's last listing. `pub fn set_news_file(&self, file: Option<PathBuf>)` replaces the record with `PrNews::load(file)`. Accessors `new_prs()` and `mark_seen(main)`. `pub fn listed_at(&self, main: &str) -> Option<Instant>`.
  - `list_prs` calls `PrNews::record` with `user` and sets `listed_at` after each successful listing. Its signature does not change.
  - Route `POST /api/prs/seen?path=<main>`: same-origin check as `watch::post`, 404 for a path that is not a configured main checkout, else `CACHE.mark_seen` and 204.
- `GET /api/notifications` reply adds `"newPrs": CACHE.new_prs()`.
- `Server::start` calls `prs::CACHE.set_news_file(repos.pr_news_file())` before the threads start.

- [ ] **Step 1: Write the failing tests** in `pr_news.rs`:
  - `the_first_record_marks_nothing`: record `[1, 2]` → `new_prs()` empty.
  - `an_unseen_pr_by_someone_else_is_new`: record `[1]`, then `[1, 2]` by `alice`, user `me` → `[NewPrs { repo, numbers: [2] }]`.
  - `my_own_new_pr_is_not_new`: as above with author `me` → empty; a later record of `[1, 2]` still gives empty.
  - `a_merged_and_a_new_pr_keep_the_count_and_still_mark`: `[1, 2]` then `[1, 3]` → `[3]`.
  - `a_new_pr_that_closes_leaves_the_new_set`: `[1]`, `[1, 2]`, `[1]` → empty.
  - `mark_seen_clears_only_that_repo`.
  - `the_record_survives_a_reload`: write with a temp file, `load` again, `new_prs()` equal.
  - `an_invalid_file_loads_empty_and_the_next_record_is_a_baseline`.
- [ ] **Step 2: Write the failing tests** in `prs.rs`: `list_prs_records_new_prs_and_the_listing_time` (stub runner, two listings). In `watch.rs`: `notifications_carry_new_prs` asserts the reply holds `"newPrs": [{"repo": "/m", "numbers": [2]}]`. In `tests/server.rs`: `post_prs_seen_clears_the_marks` (204, then `newPrs` empty) and `post_prs_seen_of_an_unknown_path_is_404`, plus the cross-origin 403.
- [ ] **Step 3: Run** `cargo test -p jam-board-core`. Expected: FAIL to compile.
- [ ] **Step 4: Implement** the interfaces above.
- [ ] **Step 5: Run** `just build` in `app/`. Expected: PASS.

### T3: Background PR poller
- source: plan task 3
- status: done
- commit: .@c9ab6c5

Global constraints: only the server calls GitHub. At most one background `gh pr list` at a time, never two within 60 s. Jitter factor 0.8 to 1.2. Wake every 15 s. Minimum gap 60 s. No new crate dependencies. Inject the clock and the random source in tests. The workspace checks are `just build` in `app/`, and each task leaves it green. Crates: `jam-factory-store`, `jam-board-core`, `jam-board` (TUI). New files start with the license header of `app/header.txt`. The spec is `spec.md` of this session (read it with the `jam-factory` `read_file` tool).

Earlier tasks added `RepoList::poll_intervals() -> Result<BTreeMap<PathBuf, Option<Duration>>, String>` and `RepoList::pr_news_file()` (T1), and `PrCache::listed_at(main) -> Option<Instant>`, with `list_prs` recording new PRs (T2).

**Files:**
- Create: `app/core/src/server/pr_poll.rs`
- Modify: `app/core/src/server/mod.rs` (module, start the thread when `repos.pr_news_file()` is `Some`, as the watch thread starts on `watches_file`)

**Interfaces:**
- Consumes: `RepoList::poll_intervals`, `RepoList::github_user`, `prs::list_prs`, `PrCache::listed_at`, `repos::find_main`.
- Produces in `pr_poll.rs`:
  - `pub const WAKE_EVERY: Duration = Duration::from_secs(15);`
  - `pub const MIN_GAP: Duration = Duration::from_secs(60);`
  - `pub struct Schedule` (default empty) with:
    - `pub fn next(&mut self, now: Instant, intervals: &BTreeMap<PathBuf, Option<Duration>>, listed_at: &dyn Fn(&str) -> Option<Instant>, random: &mut dyn FnMut() -> f64) -> Option<PathBuf>`: drops repos missing from `intervals` or set to `None`. Gives a repo with no due time a due time of `now + interval × random()`. Moves a repo's due time to `listed_at + interval × (0.8 + 0.4 × random())` when `listed_at` is later than its last poll. Gives `None` while `now` is within `MIN_GAP` of the last poll end. Else gives the due repo with the earliest due time, or `None`.
    - `pub fn polled(&mut self, main: &Path, end: Instant, interval: Duration, random: &mut dyn FnMut() -> f64)`: records the poll end and sets the next due time to `end + interval × (0.8 + 0.4 × random())`.
  - `pub fn start(repos: Arc<dyn RepoList>, stop: Arc<AtomicBool>) -> io::Result<JoinHandle<()>>`: thread `jam-board-prs`. Each wake reads `poll_intervals`, asks `next`, runs `list_prs` with `SystemRunner` and `prs::CACHE` for the chosen repo, calls `polled`, then sleeps `WAKE_EVERY`. A failed list or config read is skipped until the next wake. `random` comes from `std::collections::hash_map::RandomState` hashing a counter, mapped to `[0, 1)`.
  - `random()` gives values in `[0, 1)`.

- [ ] **Step 1: Write the failing tests** in `pr_poll.rs`, with a fixed `now`, a scripted `random` and plain `Instant` arithmetic:
  - `a_new_repo_is_due_within_its_first_interval`: random `0.5`, interval 10 min → not due at `now + 4 min`, due at `now + 5 min`.
  - `the_next_due_time_has_jitter_between_0_8_and_1_2`: `polled` with random `0.0` gives due at `end + 8 min`; with `0.999` just under `end + 12 min`.
  - `only_one_repo_per_wake_and_never_within_the_gap`: two due repos → `next` gives the earliest, `polled` at `t`; `next` at `t + 59 s` gives `None`; at `t + 60 s` gives the other.
  - `a_repo_turned_off_or_removed_is_never_polled`: interval `None` or missing key → `next` never gives it.
  - `a_tui_listing_moves_the_due_time`: `listed_at` after the last poll → due time moves to `listed_at + jittered interval`.
  - `random_stays_in_0_to_1`: 1000 draws all in `[0, 1)`.
- [ ] **Step 2: Run** `cargo test -p jam-board-core pr_poll`. Expected: FAIL to compile.
- [ ] **Step 3: Implement** `Schedule`, `start` and the wiring in `Server::start`.
- [ ] **Step 4: Run** `just build` in `app/`. Expected: PASS.

### T4: TUI data for new PRs and single-repo listing
- source: plan task 4
- status: done
- commit: .@9179496

Global constraints: only the server calls GitHub; the TUI reads the local server. No new crate dependencies. The workspace checks are `just build` in `app/`, and each task leaves it green. Crates: `jam-factory-store`, `jam-board-core`, `jam-board` (TUI). The spec is `spec.md` of this session (read it with the `jam-factory` `read_file` tool).

Earlier tasks made the server answer `GET /api/notifications` with an extra `"newPrs": [{"repo": "<main path>", "numbers": [N, ...]}]`, and `POST /api/prs/seen?path=<main path>` clear them (204).

**Files:**
- Modify: `app/tui/src/model.rs` (`Marks`)
- Modify: `app/tui/src/board.rs` (`RepoRow`, `build`)
- Modify: `app/tui/src/client.rs` (`Api::seen`)
- Modify: `app/tui/src/app.rs` (`Action` variants only)
- Modify: `app/tui/src/actions.rs`, `app/tui/src/run.rs`
- Modify: every test stub that implements `Api` (`poll.rs`, `refresh.rs`, `actions.rs`, `run.rs`, `stats.rs` if any)

**Interfaces:**
- Produces: `Marks::new_prs: Vec<NewPrs>` with `#[serde(default, rename = "newPrs")]`, and `#[derive(Deserialize, Debug, Clone, PartialEq)] pub struct NewPrs { pub repo: String, pub numbers: Vec<u64> }` in `model.rs`.
- Produces: `RepoRow::new_prs: HashSet<u64>`, filled by `board::build` from `marks.new_prs` for the row's `main`.
- Produces: `Api::seen(&self, main: &str) -> Result<(), String>`; `Client` sends `POST /api/prs/seen?path=<encoded main>` with `TIMEOUT`.
- Produces: `Action::Seen { main: String }` runs `api.seen(main)`, then requests a cache cycle like `Action::Dismiss`.
- Produces: `Action::ListPrs { main: String }` runs `api.prs(main, false)` on a worker thread. A reply error or a transport error becomes the action error in the footer. Success requests a cache cycle. It never blocks the UI thread.

No key gives these actions yet; task T5 wires the keys.

- [ ] **Step 1: Write the failing tests:** `model.rs` `marks_read_new_prs` (and an old reply without `newPrs` still parses); `board.rs` `a_repo_row_holds_its_new_prs`; `client.rs` `seen_posts_the_encoded_main` (`/api/prs/seen?path=%2Fm`); `actions.rs` `seen_calls_the_api` and `list_prs_lists_fresh_and_reports_errors`.
- [ ] **Step 2: Run** `cargo test -p jam-board`. Expected: FAIL to compile.
- [ ] **Step 3: Implement** the interfaces above.
- [ ] **Step 4: Run** `just build` in `app/`. Expected: PASS.

### T5: PRs pane replaces the PRs modal
- source: plan task 5
- status: done
- commit: .@8371aff

Global constraints: the TUI reads the local server only. No new crate dependencies. The workspace checks are `just build` in `app/`, and each task leaves it green. Crates: `jam-factory-store`, `jam-board-core`, `jam-board` (TUI). The spec is `spec.md` of this session (read it with the `jam-factory` `read_file` tool).

Earlier task T4 added `RepoRow::new_prs: HashSet<u64>`, `Action::Seen { main }` and `Action::ListPrs { main }` in the TUI.

**Files:**
- Modify: `app/tui/src/app.rs` (`Pane::Prs`, pane state, keys, clicks; remove `PrList`, `modal`, `modal_key`)
- Modify: `app/tui/src/ui.rs` (layout, pane 3, marks; remove `draw_modal` and the checkout mark column)
- Modify: `app/tui/src/help.rs`
- Modify: `GLOSSARY.md`

**Interfaces:**
- Consumes: `RepoRow::new_prs`, `Action::Seen`, `Action::ListPrs` from T4.
- Produces: `Pane::Prs`, titled `[3]-PRs · {repo name}`.
- Produces: `App` holds the PRs pane state: the selected PR (index and number) and the filter. It reselects its PR across boards and across repo changes, as `PrList` did. `App::prs_filter() -> Option<&Filter>` and `App::shown_prs() -> Vec<&Pr>` for drawing.
- `shown_prs` leaves out every PR whose `branch` is in the repo's `branches`, then applies the filter.

Behaviour:
- `1`, `2`, `3` focus the panes. A click in pane 3 focuses it and selects the PR; a double click does nothing.
- Pane 3 follows the selection of pane 2.
- Enter on a main line in pane 2: gives `Action::ListPrs { main }` and focuses pane 3.
- Enter on a main line in pane 1: selects the same repo in pane 2, gives `Action::ListPrs { main }`, focuses pane 3.
- Esc on a main line in pane 2 with a non-empty `new_prs`: gives `Action::Seen { main }`.
- In pane 3: `/` filter, Esc clears the filter, ↑↓ `j` `k` move, `c` checkout, `r` checkout and review, `o` opens the PR on GitHub, `?` help. Typing mode of the filter takes the keys as in the modal.
- Clicks stay off while the help page, a dialog or a filter in typing mode is open.

Layout and drawing:
- Vertical: pane 1 `Percentage(60)`, bottom row `Percentage(40)`, footer `Length(1)`.
- Bottom row horizontal: pane 2 `Length(content width + borders + padding)`, pane 3 `Fill(1)`.
- Pane 2 PR count: orange `▲` (the `ORANGE` const) after one space when `new_prs` is non-empty, as the action mark of a worktree row.
- Pane 3 PR number: orange `▲` after one space when the number is in `new_prs`.
- Pane 3 texts: `Loading…` while the repo's `prs` is `None`, `No PRs` when none is left to show, `No matching PRs` with a filter.

Help and glossary:
- Help: the Repos section says `enter` "List the PRs in the PRs pane" and `esc` "Dismiss the new PR mark". Replace the `PRs modal` section with a `PRs pane` section with the same keys minus the checkout column wording. Add `3` "Focus the PRs pane".
- `GLOSSARY.md`: replace **PRs modal** with **PRs pane**: "The bottom right pane of Jam Board. It lists the open PRs of the repo selected in the Repos pane, without the PRs a worktree holds. It checks out a PR into a worktree and opens it in Rex, and can start a review there." Update **Repos pane** to "bottom left pane". Update **Main line**: "It lists its repo's PRs in the PRs pane and creates worktrees." Update **Filter** to name the PRs pane. Add **New PR mark**: "The orange `▲` right of a repo's PR count in the Repos pane, and right of the PR number in the PRs pane, for a PR opened by someone else since the last dismissal. Jam Board's server finds new PRs by polling GitHub."

Review focus for this task: pane 3 with a filter that matches nothing, and with every PR checked out, shows the empty text and `c` does nothing. Enter on a main line in pane 1 for a repo with an error still selects that repo and focuses pane 3.

- [ ] **Step 1: Port the modal tests** in `app.rs` to pane 3: moving, `c`/`r` checkout, `o`, filter by number, title and author, Esc removes the filter, filter and PR kept across boards, help over pane 3. Delete the tests that only make sense for a modal (open and close, closes without its repo).
- [ ] **Step 2: Write the failing tests** in `app.rs`:
  - `enter_on_a_repo_line_lists_its_prs_and_focuses_the_prs_pane`.
  - `enter_on_a_main_line_in_pane_1_selects_the_repo_and_focuses_the_prs_pane`.
  - `esc_on_a_repo_with_new_prs_marks_them_seen` and `esc_on_a_repo_without_new_prs_does_nothing`.
  - `the_prs_pane_follows_the_repos_selection`.
  - `the_prs_pane_hides_checked_out_prs`.
  - `c_in_an_empty_prs_pane_does_nothing` (all PRs checked out, and filter with no match).
  - `three_focuses_the_prs_pane` and `a_click_in_the_prs_pane_selects_a_pr`.
  - `enter_in_pane_1_on_a_repo_with_an_error_still_focuses_the_prs_pane`.
- [ ] **Step 3: Write the failing tests** in `ui.rs`: `the_worktrees_pane_takes_60_percent_and_the_bottom_row_40` (on a 100-row buffer), `the_repos_and_prs_panes_sit_side_by_side`, `a_repo_with_new_prs_shows_an_orange_mark_after_its_count`, `a_new_pr_shows_an_orange_mark_after_its_number`, `the_prs_pane_shows_loading_then_empty_texts`. Remove the modal drawing tests.
- [ ] **Step 4: Run** `cargo test -p jam-board`. Expected: FAIL.
- [ ] **Step 5: Implement** the behaviour above and remove the modal code.
- [ ] **Step 6: Update** `help.rs` and `GLOSSARY.md` as stated.
- [ ] **Step 7: Run** `just build` in `app/`. Expected: PASS. `grep -rn -i "modal" app/tui/src GLOSSARY.md` gives no hit about the PRs modal.

### T6: Only the poller and the TUI's PR listing count as new-PR checks
- source: round 1 F2
- status: done
- commit: .@d21ca63

Global constraints: only the server calls GitHub. `prPollMinutes` zero or negative turns background polling off for that repo. The workspace checks are `just build` in `app/`; on this Linux host `jam-board-desktop` fails clippy for macOS-only code outside this branch, so run fmt, clippy and tests with `--workspace --exclude jam-board-desktop`, plus the dashboard node test. The spec is `spec.md` of this session (read it with the `jam-factory` `read_file` tool).

**Problem (round 1 F2, should-fix):** `list_prs` in `app/core/src/server/prs.rs:555` (555-556) records news (`cache.news().record`) and stamps the listing time (`cache.times()`) for every caller. The watch thread calls `list_prs` for every configured repo when `githubUser` is set, at startup and every 5 minutes (`app/core/src/server/watch.rs:367`, called from watch.rs:750 and watch.rs:764). `GET /api/repos/github` calls it too (`app/core/src/server/repo_github.rs:194`). So:
- a repo with `prPollMinutes: 0` or negative still gets new PR marks within 5 minutes;
- a repo with `prPollMinutes: 30` is still checked every 5 minutes;
- the watch thread checks every repo back to back, with no spread;
- the poller counts these listings as polls (`app/core/src/server/pr_poll.rs:72`), so its due times keep moving behind the watch thread's fixed checks.

Evidence: a probe test with a `RepoList` whose GitHub user is `me` and whose `poll_intervals` returns `{/m: None}`, a gh stub returning `[#1]` then `[#1, #2]`, and two calls to `Watches::poll_github` leaves `cache.new_prs()` = `[NewPrs { repo: "/m", numbers: [2] }]`.

**Fix:** Move the `record` call and the `times` stamp out of `list_prs`, so `list_prs` only lists and caches. Add a function in `prs.rs` that lists and then records and stamps, for example `pub fn check_prs(main: &Repo, user: Option<&str>, runner: &dyn Runner, cache: &PrCache) -> Result<Vec<Pr>, String>`. Call it only from:
- `pr_poll::wake` (the background poller);
- the `GET /api/prs` route (`list` in `prs.rs`), which serves TUI Enter and ⌘r.
The watch thread and `GET /api/repos/github` keep calling `list_prs` and never touch the new-PR record or the listing time.

**Tests:**
- In `watch.rs`: `the_watch_poll_never_marks_new_prs`: the probe above (two `poll_github` calls, `[#1]` then `[#1, #2]` by another author) leaves `cache.new_prs()` empty and `cache.listed_at("/m")` `None`.
- In `prs.rs`: adapt `list_prs_records_new_prs_and_the_listing_time` to the new function, and add `list_prs_alone_records_nothing`.
- In `repo_github.rs` or `tests/server.rs`: a `GET /api/repos/github` listing leaves the new-PR record unchanged.
- Keep the existing route test that `GET /api/prs` marks new PRs.

### T7: Shorten the poller's minimum gap so many repos keep their interval
- source: round 1 F1
- status: done
- commit: .@cf1ce6b

Global constraints: only the server calls GitHub. At most one background `gh pr list` at a time, and different repos are never polled at the same moment. The workspace checks are `just build` in `app/`; on this Linux host `jam-board-desktop` fails clippy for macOS-only code outside this branch, so run fmt, clippy and tests with `--workspace --exclude jam-board-desktop`, plus the dashboard node test. The spec is `spec.md` of this session (read it with the `jam-factory` `read_file` tool).

**Problem (round 1 F1, should-fix):** `MIN_GAP` in `app/core/src/server/pr_poll.rs:34` is 60 s, and the thread wakes every 15 s (`WAKE_EVERY`). So it polls at most one repo every 60 to 75 s across all repos. With more than about 4 repos at the 5-minute default, no repo is polled at its configured interval. README.md:204 says `prPollMinutes` is "the minutes between two background PR polls of the repo".

Evidence: a simulation of `Schedule` with 10 repos at 5 minutes, a wake every 15 s and 3 s per poll, over 60 minutes, polled each repo 5 or 6 times: one poll every 10 to 12 minutes instead of every 5.

**Fix:** Set `MIN_GAP` to 10 s and `WAKE_EVERY` to 5 s, so the poller can keep up with many repos while two polls still never run at the same moment or back to back. Keep one poll per wake. Update the doc comments of the two constants if they state the old values.

**Tests:**
- Update `only_one_repo_per_wake_and_never_within_the_gap` to the new gap: `next` at `t + 9 s` gives `None`, at `t + 10 s` gives the other repo.
- Add `ten_repos_keep_their_interval`: drive `Schedule` with 10 repos at 5 minutes, a scripted `random`, a wake every `WAKE_EVERY` and 3 s per poll, over 60 simulated minutes. Assert each repo is polled at least 10 times, and that no two poll starts are less than `MIN_GAP` apart.
