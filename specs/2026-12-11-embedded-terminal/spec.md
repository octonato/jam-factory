# Shared Rex session templates

## Problem and intended behavior

Jam Board TUI currently creates one shell for a worktree's Rex session. A user needs reusable environment layouts with commands, nested splits and floating terminals, and keyboard focus on a chosen pane after setup. Several org/repos must be able to reference the same template file.

## Configuration and paths

Add optional `rexTemplate` to a repo entry in `~/.jam-factory/config.json`. Its value is the path of a shared JSON template file, not a template name or an inline per-repo definition. Absolute paths are used directly; ordinary relative paths resolve from `~/Sources`; `~/...` expands from the current user's home. Reject empty/non-string configured values. Two unrelated repo entries may reference the same file. The repo's configured main checkout determines which reference applies; its linked worktree is the directory where every template terminal starts.

Example: `"rexTemplate": "octonato/dotfiles/rex/dev.json"` resolves to `~/Sources/octonato/dotfiles/rex/dev.json`. An absolute path may point anywhere the user can read.

Repos without this setting keep the current single-shell behavior. Read template content only when a missing Rex session is about to be created; an existing session reopens even if its template file was changed, removed or malformed.

## JSON template contract

A template is an object containing `layout`, optional `floating` (defaults to an empty list), and required `focus`.

A layout node is exactly one of:
- `{"block":{"id":"agent","command":["claude"]}}`: a terminal with a unique, nonblank string id of at most 128 characters and an optional nonempty command array. Its first element is a nonempty executable string; remaining string arguments are passed exactly, including empty arguments. Omit command to open the existing default login shell.
- `{"split":{"direction":"horizontal","ratio":0.6,"before":<node>,"after":<node>}}`: nested layouts. Direction is `horizontal` for left/right or `vertical` for above/below. Ratio is optional, defaults to 0.5, and must be finite and strictly between 0 and 1.

Each floating entry contains `bounds` as `[x,y,width,height]` fractions inside the window and `layout` as another layout node. Require finite values, x/y >= 0, width/height > 0, and x+width/y+height <= 1.

Ids are unique across the base layout and every floating layout. `focus` is one of those ids and may name a floating block. Reject unknown fields and malformed node shapes rather than silently accepting typos. Validate the entire template before creating any Rex block. An unreadable or invalid template gives a useful error with its path and creates no fallback shell or partial environment.

Every generated terminal uses `com.superlogical.terminal.shell`, its id as its label, and the selected worktree's absolute path as cwd. Commands are executable-and-argument arrays passed unchanged using Rex's existing login-shell environment behavior; this feature performs no shell interpolation. The user can explicitly run a shell in the command array if needed. All panes start in the worktree root in this first version.

## Creation, reuse and focus

Retain the current session labels and matching behavior. Cover all TUI paths which can create a session: Enter on a worktree, creation of a worktree, PR checkout, and review actions.

For a missing session with a template:
1. Resolve, read and fully validate its template and ensure the worktree directory exists.
2. Create the session's initial window with the tiled layout.
3. Add floating layers in template order to that same window.
4. Map template ids to the block ids Rex returns in before/after traversal order.
5. Explicitly focus the requested pane after setup is complete, then show the session in Rex.app.

For a new templated session, final template focus wins over implicit focus caused by new floating blocks or a review action's extra tab. A review action still starts its requested review command. Reopening or reviewing an existing session does not reconstruct the template or reapply its chosen focus.

Use the installed Rex CLI/API, including session-scoped CLI invocations for new layers and focus; no embedded terminal, custom socket client, background watcher or Rex configuration change is needed.

Rex makes each create/layout request atomic but the whole sequence spans several calls. On a later request failure, stop, report the failed step and the created session id, and preserve programs already started. Do not retry creation automatically or silently duplicate blocks. Do not destroy a session to roll back running work.

## Acceptance and verification

- Two repo entries can share one absolute or Sources-relative template file, independently of their checkout locations.
- A template can make nested left/right and above/below splits and floating blocks; every generated terminal receives the worktree cwd and exact argv.
- Final focus targets an explicit tiled or floating pane by returned block id after all setup calls, including a creation-triggering review action.
- Reopening an existing session makes no template-file reads or layout/focus changes.
- Missing configuration preserves current one-shell behavior.
- Invalid focus ids, duplicate ids, bad commands, ratios, bounds, unknown fields and unreadable files fail before Rex creation.
- Failures during floating-layer creation or final focus report the surviving session without destroying or recreating it.
- Regression tests use temporary homes/files and a recording Runner. No test touches a live Rex session or the user's configuration.
- Run the relevant Rust builds/tests, formatting and project quality gates. Update README with a complete reusable example and add `Rex template` to GLOSSARY.md in the implementation change.

## Assumptions

- The path requested by the user is a repo entry's reference to a reusable template file. Template contents live outside the repo mapping and may be shared across org/repos.
- JSON is the template format; template code execution, environment variable overrides, per-pane cwd overrides and a template editor are out of scope.
- Required focus uses a template-local block id, not a screen coordinate or a pane's position.
- Existing direct Rex.app commands and unrelated desktop terminals remain outside this feature.
