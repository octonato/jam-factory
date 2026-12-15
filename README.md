# Jam Factory

> **Disclaimer**: this is a set of Claude, Codex and Gemini commands that I use. It includes my personal AI software factory together with the Jam Board Desktop app to visualize the ongoing sessions. This is a WIP, has lots of loose ends and is poorly documented. And it's a moving target.

Plugins for code assistants that run coding like a jam session.

Vibe coding follows the mood.
A jam session has pace, theory and discipline, and still leaves room for creativity.
In Jam Factory, the orchestrator keeps the tempo.
It takes each session through spec, plan, implement, verify and triage.
You supervise the session and nudge it in the direction you want.

AI agents write more of our code every day. The engineer still owns the result.
To lead the session, the engineer needs a sharp grasp of the code, the design, and the craft.
That knowledge fades when the agent does all the work.
So these plugins hand work to agents, but leave the thinking to the engineer.

For example:

- `/jam:take` runs one session through the factory, from spec to a branch ready for review.
- `/jam:just-vibe` runs a quick task with no spec, plan or review.
- `/jam:checks` reports problems in comments and docs. It changes nothing.
- `/jam:walk-through` explains a code path or a change, one step at a time. It saves the walk as a factory session that you read on Jam Board Desktop.

## Requirements

- One supported assistant installed and working: Claude Code, Codex, Gemini CLI, or Antigravity (agy).
- [Superpowers](https://github.com/obra/superpowers), installed for your chosen assistant. The factory uses it for specs and plans; the review workflows use it for code review. Follow its installation instructions for your assistant.
- **Claude Code only:** Claude Code v2.1.292 or later for the review skills, and the `pr-review-toolkit` plugin for the extra reviewers offered by `/jam:review`. Codex, Gemini and Antigravity do not require Claude Code or its `pr-review-toolkit` plugin.
- Git for branch and commit operations. GitHub workflows also need the [GitHub CLI](https://cli.github.com/) (`gh`), authenticated with `gh auth login`.

## Install

Choose your assistant below, then complete the shared [factory setup](#factory-setup).

### Claude Code

From inside Claude Code:

```text
/plugin marketplace add octonato/jam-factory
/plugin install jam@jam-factory
```

The first command registers the marketplace; the second installs `jam` from `claude-plugin/`. Run `/plugin` to manage installed plugins, or `/plugin uninstall jam@jam-factory` to remove it.

For development, clone the repository and register its absolute path instead of `octonato/jam-factory`:

```sh
git clone https://github.com/octonato/jam-factory
```

Then, from inside Claude Code:

```text
/plugin marketplace add /absolute/path/to/jam-factory
/plugin install jam@jam-factory
```

### Codex

Clone the repository:

```sh
git clone https://github.com/octonato/jam-factory
```

Register `codex-plugin/` in your personal marketplace at `~/.agents/plugins/marketplace.json`. Create the parent directories if needed. If you already have a marketplace, add the `jam` entry to its `plugins` array; otherwise use:

```json
{
  "name": "local",
  "plugins": [
    {
      "name": "jam",
      "source": {
        "source": "local",
        "path": "/absolute/path/to/jam-factory/codex-plugin"
      },
      "policy": {
        "installation": "AVAILABLE",
        "authentication": "ON_INSTALL"
      },
      "category": "Productivity"
    }
  ]
}
```

Replace the example path with your checkout's absolute path. Restart your client, open the plugin browser (`/plugins` in Codex CLI), install `jam` from your local marketplace, and start a new session. See the [official local plugin instructions](https://developers.openai.com/plugins/build/plugins#install-a-local-plugin-manually).

Codex invokes these skills with `$jam:take`, `$jam:review`, and so on.

### Gemini CLI

Clone the repository and link its Gemini extension:

```sh
git clone https://github.com/octonato/jam-factory
gemini extensions link /absolute/path/to/jam-factory/gemini-plugin
```

Replace the example path with your checkout's absolute path, then start a new Gemini session. The link uses the files in your checkout, so it also works for development. See the [Gemini extension reference](https://geminicli.com/docs/extensions/reference/#link-a-local-extension).

The current extension stores commands directly under `commands/`, so Gemini exposes `/take`, `/verify`, and so on. Check `/help` for the loaded commands. Gemini derives command names from their [paths within the extension](https://geminicli.com/docs/extensions/reference/#custom-commands).

### Antigravity (agy)

Clone the repository and install its Antigravity plugin:

```sh
git clone https://github.com/octonato/jam-factory
agy plugin install /absolute/path/to/jam-factory/antigravity-plugin
```

Replace the example path with your checkout's absolute path. You can manage installed plugins with `agy plugin list` or remove with `agy plugin uninstall jam`.

Antigravity invokes these skills with `/jam:take`, `/jam:review`, and so on. The agents read your rules from `~/.gemini/GEMINI.md`, and from the project's `GEMINI.md` and `AGENTS.md`.

### Factory setup

The factory keeps session state in files outside your Git repositories. The `jam-factory-mcp` server owns those files. The Claude Code plugin reaches it over HTTP as the `jam-factory` MCP server. The other plugins start it on stdio under the same name. The skills read and write session files only through that server.

Install the server from a clone of this repository. The build needs [rustup](https://rustup.rs/) and [mise](https://mise.jdx.dev/). `mise install` adds `just`, Node and the Tauri CLI:

```sh
cd /absolute/path/to/jam-factory
mise install
just install
```

`just install` builds Jam Board Desktop, `jam-factory-mcp`, `jam-factory-server`, `jb` and Jam Board (`jam-board`). It copies the four binaries to `~/.local/bin`, which must be on your `PATH`. It copies `Jam Board Desktop.app` to `/Applications`. It removes `Jam Board.app` and `jam-board-tui`, the names of older installs.

`just install` signs Jam Board Desktop with a stable code-signing identity. macOS then treats each new build as the same app, so the app keeps its GitHub sign-in across installs. Create the identity once, before the first install:

```sh
just create-signing-cert
```

The recipe creates a self-signed certificate named `Jam Board Dev` in your login keychain. macOS asks for your password to trust it for code signing. To sign with another identity, set `JAM_BOARD_SIGNING_IDENTITY` to its name. The install stops when the identity is missing.

`just install` also installs a launchd agent that keeps `jam-factory-server` running on port 8731. Jam Board, Jam Board Desktop and the editors read sessions from `jam-factory-server`. Jam Board Desktop shows an error when `jam-factory-server` is down. The log is `~/.jam-factory/logs/server.log`.

To install one part, run one of these recipes. Each runs the gates first, like `just install`:

| Recipe | What it installs |
|---|---|
| `just install-board` | Jam Board Desktop, `jb` and `jam-board`. It leaves the server agent running, so open agent sessions keep their MCP connection. |
| `just install-mcp` | `jam-factory-mcp`. It then restarts the server agent, which starts the new HTTP MCP. |
| `just install-server` | `jam-factory-server` and its launchd agent. It then reloads the agent. |

Quit and reopen Jam Board Desktop after `just install-board` to run the new version.

`jam-factory-server` serves the dashboard at `http://127.0.0.1:8731/dashboard.html`. The port in that URL follows `port` in `~/.jam-factory/config.json`.

Press `?` on any Jam Board Desktop page to list the keyboard shortcuts of every page. Press `?` or `Esc` to close the list.

Press `?` in Jam Board to open its help page, which lists every key. Press `Esc` to close it.

To stop the agent and remove it with `jam-factory-server`, run this at the repository root:

```sh
just app::uninstall-server
```

`jam-factory-mcp` keeps every session under one root folder, `~/.jam-factory/factory` by default. To use another folder, set `root` in `~/.jam-factory/config.json`. A leading `~/` expands to your home folder. To run `jam-factory-server` on another port, set `port` to a number from 1 to 65535:

```json
{ "root": "~/Sources/factory", "port": 9000 }
```

The environment variable `JAM_FACTORY_PORT` overrides `port` for `jam-factory-server`, Jam Board and Jam Board Desktop. It must be a number from 1 to 65535. `./try-branch` uses it to run a second server and Jam Board Desktop, as [Try a branch's Jam Board Desktop](#try-a-branchs-jam-board-desktop) shows.

`jam-factory-server` starts `jam-factory-mcp --http`, which serves the factory tools at `http://127.0.0.1:8732/mcp` while the server runs. The Claude Code plugin connects to it there. To serve it on another port, set `mcpPort` to a number from 1 to 65535. The environment variable `JAM_FACTORY_MCP_PORT` overrides `mcpPort`.

The MCP answers only requests whose Host header is `127.0.0.1` or `localhost` with the MCP port. To accept another host name, such as the one a VM uses to reach the host, add it to `allowedHosts`. Each entry is a non-empty host name, without a `:` or a `/`. The MCP accepts it with the MCP port:

```json
{ "mcpPort": 9001, "allowedHosts": ["host.lima.internal"] }
```

The Claude Code plugin reads the MCP URL from the environment variable `JAM_FACTORY_MCP_URL`, `http://localhost:8732/mcp` by default. Set it when you change `mcpPort`, or when the agent runs in a VM, as [Run agents in a VM](#run-agents-in-a-vm) shows.

To list main checkouts in the Jam Board Desktop pop-ups (⇧⌘B, ⇧⌘W and ⇧⌘G) and on its PRs pages, set `repos` to an object keyed by each repo's local `org/repo`:

```json
{
  "repos": {
    "acme/foo": { "github": "acme/acme-foo" },
    "acme/bar": { "location": "~/Code/acme/bar/main" },
    "octonato/jam-factory": { "specDir": "specs" }
  }
}
```

Each key is two non-empty parts split by one `/`. Each value is an object with these optional fields:

- `location`: the path of the main checkout, `~/Sources/{key}/main` by default. A leading `~` expands to your home folder. The path must be absolute after expansion.
- `github`: the repo's GitHub `owner/name`, the key by default. It must be two non-empty parts split by one `/`.
- `specDir`: the folder, relative to the worktree root, that receives the session files. It must not be empty or absolute, and it must not hold a `..` segment. Without it, the repo never commits session files. [Commit and archive](#commit-and-archive) describes it.
- `prEnabled`: `true` when you open a PR for the repo's branches, `false` when you merge them into the base yourself. `true` by default. `/jam:finalize-session` reads it.
- `name`: the title of the repo tile. Without it, the tile shows the GitHub name. It must not be blank.
- `rexTemplate`: a nonblank path to a shared JSON file describing the Rex session the TUI creates for a worktree. See [Rex session templates](#rex-session-templates).
- `prPollMinutes`: the minutes between two background PR polls of the repo, 5 by default. Zero or a negative value turns polling off.

An empty object, such as `"acme/foo": {}`, lists the repo at `~/Sources/acme/foo/main` with the GitHub name `acme/foo`. The key must match the folders of `location`: the name of the folder above the checkout's parent, then the parent's name. `~/Code/acme/bar/main` gives `acme/bar`, so it fits only the key `acme/bar`. Jam Board Desktop lists the repos in the key order of the file.

A bad key or value, or a key that does not match its `location`, is a config error: Jam Board Desktop lists no repos and shows the error. Jam Board Desktop ignores unknown fields. Two errors point to the old format:

- A `repos` list of paths gives `repos is a list; use an object keyed by org/repo, see the README`. Move each path into the `location` of its key.
- A top-level `github` map gives `github moved into each repos entry`. Move each GitHub name into the `github` of its key.

A session's `worktree` must be the main checkout of the `repos` entry for the session's `org/repo`, or one of that checkout's linked worktrees. `jam-factory-mcp` refuses any other path with the error `forbidden`. So add each repo you run sessions in to `repos`.

The ⇧⌘B and ⇧⌘W pop-up lists each checkout with its linked worktrees. A worktree's page lists its live sessions and runs a shell or lazygit in each tab. When the worktree's branch has an open PR, the page's card is the PR's row as the PRs page shows it, with the reviewed and draft chips and the worktree's actions. `jam-factory-server` reads `repos` on each request, so a change to `repos` needs no restart.

Jam Board Desktop runs each terminal on the host, in the worktree folder: a shell tab runs `$SHELL -l`, a Claude tab runs `$SHELL -l -i -c claude`, a review tab runs `$SHELL -l -i -c 'claude "/jam:review"'`, and a lazygit tab runs `lazygit`. To run every terminal through another command, such as a script that runs it in a VM, set `terminalWrapper` to that command and its arguments. Jam Board Desktop appends the terminal's program and arguments, and runs the result in the worktree folder. With this setting, a shell tab runs `sb $SHELL -l`:

```json
{ "terminalWrapper": ["sb"] }
```

`terminalWrapper` must be a non-empty list of non-empty strings. Jam Board Desktop finds the command on the `PATH` of `jam-factory-server`, then in `/opt/homebrew/bin` and `/usr/local/bin`. The launchd agent's `PATH` holds only the system folders, so save the command in one of these two folders, or give its absolute path. Jam Board Desktop reads `terminalWrapper` each time it opens a terminal, so a change applies to the next terminal. When `terminalWrapper` is not valid, Jam Board Desktop opens no terminal and shows the error in the tab.

To create a worktree, press `b` on the PRs page of a main checkout. Enter the worktree name. Jam Board Desktop creates a new branch at the main checkout's HEAD in a sibling folder named after the worktree, then opens the worktree page. To prefix the branch with your GitHub user, set `githubUser`. With `"githubUser": "octonato"`, the name `rate-limit` gives the branch `octonato/rate-limit` in the folder `rate-limit`:

```json
{ "githubUser": "octonato" }
```

The home page of Jam Board Desktop shows one tile per repo in `repos`, in the key order of the file. A tile shows the repo's GitHub name, its latest release or newest tag, and its counts of open PRs, worktrees, sessions that are not done, and terminal tabs. The session and terminal icons take the color of the most urgent state. Click a tile to open its PRs page, or ⌘-click it to open the PRs page in its own window. The refresh button of a tile reloads its GitHub data with `gh`, and `+` creates a worktree. A repo whose checkout has an error shows only the error. Click the title in the header to return to the home page.

A worktree's GitHub tab shows the worktree's GitHub page inside Jam Board Desktop. Jam Board Desktop takes the first page it finds:

1. The PR in `.nogit/pr.md`.
2. The branch's PR, open, closed or merged.
3. The issue in `.nogit/issue.md`.
4. The repo page.

A worktree opens on its GitHub tab, unless it has a terminal tab. The tab keeps GitHub pages and opens other links in your default browser. If your GitHub organization signs in through an identity provider such as Okta, set `githubSignInHosts` to the provider's hosts. The tab then keeps the sign-in pages too. Each entry is a host, such as `sso.example.org`, or `*.` plus a domain, such as `*.okta.com`. A `*.` entry matches every subdomain of the domain, but not the domain itself:

```json
{ "githubSignInHosts": ["*.okta.com"] }
```

Jam Board Desktop reads `githubSignInHosts` when a window first shows its GitHub tab. Reopen the window after a change. The tab shows an error when an entry is not a valid host.

Press ⇧⌘G while a GitHub tab shows to open the GitHub pop-up over it. Type to filter the rows. Press ↑ and ↓ to move, `Enter` to run the selected row and `Esc` to close. When the tab shows a PR or an issue of a repo in `repos`, the pop-up lists an action row first:

- **Check out PR #N** checks out the PR into a new sibling worktree, or finds the worktree that holds it. A new worktree gets the PR title and link in `.nogit/pr.md`. Then it opens the worktree in its own window.
- **Start work on issue #N** asks for the worktree name, with a suggested name in the field. The suggestion joins the first 4 words of the issue title with `_`, in lowercase, and appends `_N`. Every character that is not a letter or a digit splits words. The issue `[FOO] Add rate-limit: per tenant` #45 gives `foo_add_rate_limit_45`, and a title with no words gives `issue_45`. Edit the name, or press `Enter` to keep it. Jam Board Desktop creates the worktree as `b` does on the PRs page. It writes the issue title and link to `.nogit/issue.md` in the worktree, then opens the worktree in its own window.

Then the pop-up lists each repo in `repos` by its local `org/repo`, with its GitHub `owner/name` when the two differ. `Enter` on a repo loads its GitHub page in the tab.

The pop-up finds the repo of a PR or an issue by the repo's GitHub name. When the repo has another name on GitHub, set `github` in its `repos` entry. If `acme/bar` lives on GitHub as `acme/acme-bar`, its PR and issue pages show no action row until you set it:

```json
{ "repos": { "acme/bar": { "github": "acme/acme-bar" } } }
```

The Go menu of Jam Board Desktop holds the board-wide keys: ⇧⌘B, ⇧⌘W, ⇧⌘T, ⇧⌘G, ⌥⌘[, ⌥⌘], ⌘T, ⌘G, ⌘S, ⌘N and ⌘0. The menu gets these keys before the focused view does, so they work while the GitHub tab has focus. Every other key goes to the focused view.

To open a worktree from a terminal, run `jb` in it, or pass its path or a folder inside it. `jb` opens the worktree in its own Jam Board Desktop window, or focuses the window when it is open. It starts Jam Board Desktop when it is not running. The worktree must be a linked worktree of a checkout in `repos`:

```sh
jb ~/Sources/octonato/jam-factory/rate-limit
```

To start a review, press `r` on the worktree page of a linked worktree whose branch has an open PR, or click the Review button on its card. Jam Board Desktop opens a new tab that runs `claude "/jam:review"` and shows it. It names the tabs `review`, `review 2`, and so on, and reuses a name once its tab closes. Without an open PR, the page has neither the key nor the button.

To refresh the branch, press `u` on the worktree page of a linked worktree whose branch has an open PR, or click the Refresh branch button on its card. Jam Board Desktop fetches the PR head. It fast-forwards the branch, leaves it when it is already there, or resets it after a rebase or a force push. It refuses on uncommitted changes, on a branch that is not the PR's, on a PR that is not open, and on commits GitHub does not have. A reset needs GitHub to know the local head.

Any live review session watches its PR. `jam-factory-server` checks the PR's head every 5 minutes. When the head moves past the worktree's HEAD, a red dot shows on the repo tile, the PR row and the worktree card. `u` clears the dot by refreshing the branch. To dismiss the dot instead, click the dot button on the worktree card or press `x` on the worktree page. The watch ends when the PR is merged or closed, or when the worktree is removed. `jam-factory-server` keeps the watches in `~/.jam-factory/watches.json`.

To remove a worktree, press `d` on its worktree page. Jam Board Desktop first checks that the main checkout's branch, or its upstream, holds the worktree's branch. A merge or a squash merge counts. When it does not, the dialog warns that the branch is not merged yet and offers Force. Force skips the check. Otherwise, confirm in the dialog. Jam Board Desktop runs `git worktree remove`, which refuses a worktree with modified or untracked files. It then deletes the branch and closes the worktree's terminals. Jam Board Desktop then returns to the home page. A standalone window closes.

Restart `jam-factory-server` after you change `root`, `port`, `mcpPort` or `allowedHosts`:

```sh
launchctl kickstart -k "gui/$(id -u)/io.github.octonato.jam-factory.server"
```

Each session lives in `<root>/<org>/<repo>/sessions/<branch>/<session id>/`. `<repo>` is the name of the worktree's parent folder, and `<org>` is the name of the folder above it. For the worktree `~/Sources/my-team/foo/rate-limit`, `<org>` is `my-team` and `<repo>` is `foo`. `<branch>` is the last segment of the branch name: `octonato/rate-limit` gives `rate-limit`.

A branch holds one folder per session. The session id is `<category>-<YYYYMMDD-HHMM>-<short sha>`. It uses the UTC minute and HEAD at the start, such as `review-20261104-0905-3f00486`. The category tells the sessions of a branch apart, and Jam Board Desktop shows it:

- `session`: a build or vibe session of `/jam:take` or `/jam:just-vibe`.
- `review`: a review session of `/jam:review`.
- `walk`: a walk of `/jam:walk-through`.
- `lesson`: a track of `/jam:learn`.

A branch holds at most one live `session` and one live `review`, and any number of walks and lessons. So a review and a walk can run on the same branch at once, from two agent sessions. Archive a session on Jam Board Desktop to start a new one of its category.

The `jam-factory-mcp` server moves sessions of the older `<root>/<org>/<repo>/sessions/<session id>/` layout into their branch folder when it starts. A moved session's id ends with `-migrated`.

The factory shares this folder across orgs, repositories and worktrees. Create a feature branch before starting a session:

```sh
git switch -c my-feature
```

Then invoke the factory with a description: `/jam:take Add rate limiting` in Claude Code or Antigravity, `$jam:take Add rate limiting` in Codex, or `/take Add rate limiting` in Gemini.

### Rex session templates

Jam Board TUI can create reusable Rex layouts when you press Enter on a worktree, check out a PR or start a review. Set `rexTemplate` on each repo that uses the file. The configured main checkout selects the template; every terminal starts in the selected worktree's root. These two repos share the same template, even though their checkouts live in different folders:

```json
{
  "repos": {
    "acme/bar": {
      "location": "~/Code/acme/bar/main",
      "rexTemplate": "octonato/dotfiles/rex/dev.json"
    },
    "octonato/jam-factory": {
      "rexTemplate": "octonato/dotfiles/rex/dev.json"
    }
  }
}
```

Ordinary relative paths resolve from `~/Sources`: the example reads `~/Sources/octonato/dotfiles/rex/dev.json`. A `~/...` path resolves from your home folder, such as `~/dotfiles/rex/dev.json`. Absolute paths, such as `/opt/team/rex/dev.json`, are used directly. The shared file can live outside either checkout.

A complete template with nested splits, a floating terminal and initial focus on the agent pane:

```json
{
  "layout": {
    "split": {
      "direction": "horizontal",
      "ratio": 0.6,
      "before": {
        "block": { "id": "agent", "command": ["claude"] }
      },
      "after": {
        "split": {
          "direction": "vertical",
          "before": { "block": { "id": "shell" } },
          "after": {
            "block": { "id": "tests", "command": ["cargo", "test"] }
          }
        }
      }
    }
  },
  "floating": [
    {
      "bounds": [0.1, 0.1, 0.8, 0.6],
      "layout": {
        "block": { "id": "monitor", "command": ["top"] }
      }
    }
  ],
  "focus": "agent"
}
```

`horizontal` puts `before` on the left and `after` on the right; `vertical` puts them above and below. `ratio` is the fraction given to `before`, strictly between 0 and 1, and defaults to 0.5. Floating `bounds` are `[x, y, width, height]` fractions of the window, with positive dimensions that fit inside it. `floating` defaults to an empty list. Each block needs a unique, nonblank `id` of at most 128 characters. Required `focus` names any tiled or floating block's id. Unknown fields and malformed layouts are rejected.

`command` is a nonempty executable-and-arguments array. Rex receives each argument exactly, including spaces and empty arguments after the executable, using its login-shell environment. Jam Board performs no shell interpolation: `"$HOME"` remains a literal argument. To use shell syntax, explicitly request a shell, for example `["sh", "-c", "printf '%s\\n' hello"]`. Omit `command` to open the default login shell. Every pane uses the worktree's absolute path as its working directory and its id as its label.

Without `rexTemplate`, the TUI creates the usual single shell. A matching existing Rex session is reused without reading the template or reapplying focus, even if the file is now missing or invalid. For a new session, the whole file and worktree directory are checked before creation. Rex creates the tiled window, adds floating layers in file order, then explicitly focuses the requested pane before selecting the session in Rex.app. A review still starts its extra review tab; final template focus follows that command.

If a later layer or final focus fails, the TUI reports the failed step and surviving session id. Programs already started keep running. It does not destroy the session, retry creation or switch Rex.app to a partial setup. Reopening that session uses its current layout.

### Run agents in a VM

This example runs Claude Code and Codex in [Lima](https://lima-vm.io/) VMs that mount only your source trees. `jam-factory-server`, Jam Board Desktop, the factory and `jam-factory-mcp` stay on the host.

Install Lima on the host:

```sh
brew install lima
```

Each VM mounts one source tree, writable, at its path on the host. This excerpt of `~/.lima/personal.yaml` mounts `~/Sources/octonato` in the VM `personal`:

```yaml
mounts:
  - location: "~/Sources/octonato"
    writable: true
```

Lima mounts each `location` at the same path in the VM. Lima's default template also mounts your home folder: leave that entry out. Create and start the VM, which Lima names after the file:

```sh
limactl start ~/.lima/personal.yaml
```

On the host, the script `sb` runs a command in the VM that mounts the current folder, or a shell there without a command. Save it as `sb` in `/usr/local/bin` or `/opt/homebrew/bin`, where both your shell and `jam-factory-server` find it. Make it executable:

```sh
#!/bin/sh
# Runs a command, or a shell, in the Lima VM that mounts the current folder.

case "$PWD/" in
  "$HOME/Sources/acme/"*) vm=acme ;;
  "$HOME/Sources/octonato/"*) vm=personal ;;
  *)
    echo "sb: $PWD is not in a VM's source tree" >&2
    exit 1
    ;;
esac

exec limactl shell --workdir "$PWD" "$vm" "$@"
```

Each `case` line maps a host folder to the VM that mounts it. Outside these folders, `sb` prints an error, exits with 1 and starts nothing.

Run each agent through `sb`. Save this script as `claude` in a folder that comes first on your `PATH`, ahead of any real `claude`, and make it executable:

```sh
#!/bin/sh
exec sb claude "$@"
```

Save the same script as `codex`, with `codex` in place of `claude`.

Set up each VM from a shell in it, such as `limactl shell personal`:

1. Install Claude Code and Codex, and log in to each.
2. Install the jam plugin, as [Claude Code](#claude-code) and [Codex](#codex) show.
3. Point the Claude Code plugin at the MCP on the host. Add this line to `~/.profile`, which the login shell of `limactl shell` reads:

   ```sh
   export JAM_FACTORY_MCP_URL=http://host.lima.internal:8732/mcp
   ```

4. Point Codex at the same MCP. Add this entry to `~/.codex/config.toml`:

   ```toml
   [mcp_servers.jam-factory]
   url = "http://host.lima.internal:8732/mcp"
   ```

5. Install `lazygit`, and your host login shell at its host path, such as `/bin/zsh`. Jam Board Desktop's terminals run them in the VM.

Lima forwards `host.lima.internal` to the host's `127.0.0.1`. With another `mcpPort`, use that port in both URLs.

On the host, add the VM's host name to `allowedHosts` in `~/.jam-factory/config.json`, and make Jam Board Desktop run its terminals through `sb` with `terminalWrapper`:

```json
{ "allowedHosts": ["host.lima.internal"], "terminalWrapper": ["sb"] }
```

Restart `jam-factory-server` after you change `allowedHosts`. A change to `terminalWrapper` applies to the next terminal. A shell tab then runs `sb $SHELL -l`, and a Claude tab runs `claude` in the VM through `sb`.

Through `host.lima.internal`, an agent in the VM reaches every loopback port of the host, so it can call `jam-factory-server` as well as the MCP. Jam Board Desktop limits what such a call can do on the host:

- Jam Board Desktop's terminals run through `sb`, so a terminal runs in the VM of its worktree.
- Jam Board Desktop's git calls turn off the repo's hooks and fsmonitor. Its local git calls also turn off the repo's pager, external diff and signature check, the system git config and every fetch.
- Jam Board Desktop's open actions only open apps on your screen: IntelliJ, Zed, an iTerm tab or a GitHub page.

The MCP reads and writes only these places:

| Place | Read | Write |
|---|---|---|
| The session's own folder in the factory | yes | yes |
| The session's worktree | yes | no |
| Other sessions in the factory | yes | no |
| The journal of the session's org, `{root}/{org}/_journal/` | yes | yes |
| Anything else | no | no |

The MCP follows symlinks before it checks a path. It refuses any other access with the error `forbidden`.

The VM sees only what it mounts. When the agent config links to a folder outside the source tree, mount that folder at its host path too. Examples are a symlinked skills folder, or the jam checkout that a local Codex marketplace points to.

`jam-factory-server` starts the MCP, so the factory tools work only while `jam-factory-server` runs.

## Factory workflow: `/jam:take`

`/jam:take` is the main command in Jam Factory. The examples here use Claude Code and Antigravity syntax (`/jam:take`); use `$jam:take` in Codex or `/take` in Gemini. Complete the [factory setup](#factory-setup) before starting.

`/jam:take` takes one change from spec to a branch ready for review. Each session belongs to one feature branch, in the main checkout or in a worktree. A branch holds one live session at a time. You create the branch; the factory never does. It refuses to run on the base branch.

```
spec ─► plan ─► implement ─► verify(N) ─► triage(N) ─┬─► implement ─► verify(N+1) ...
                                                     └─► finalize ─► done
```

- **spec** and **plan**: the factory writes `spec.md` and `plan.md` to the session folder. It brainstorms the spec with you through `superpowers:brainstorming` when the mode asks for it. It writes the plan with `superpowers:writing-plans`.
- **implement**: a fresh `jam:implementer` agent makes each task's change. The factory then commits it. Every commit is a Conventional Commit. In each git repository, the session's first commit describes the whole session, ready to keep when you squash. Later commits describe their own task. The factory uses `fix` only for a real bug that must be fixed and deployed as soon as possible.
- **verify**: runs one review round over the branch. A round never sees earlier rounds.
- **triage**: the factory hides findings dismissed or deferred in earlier rounds. In `interactive` mode, you mark each remaining finding as fix, dismiss or defer. Then you pick `next round`, `last round` or `finalize`. In the other modes, the factory checks each finding against the code:
  - A valid must-fix or should-fix finding becomes a fix task.
  - A valid nit or an open question is deferred.
  - An invalid finding is dismissed, with the reason in `decisions.md`.

  It then picks `last round` when it added fix tasks, and `finalize` otherwise. So these modes run one verify round per call.
- **done**: the branch is yours to push, merge or open as a PR. The factory never does.

| Call | What it does |
|---|---|
| `/jam:take <description>` | Starts the branch's session from a description. |
| `/jam:take <issue>` | Starts the branch's session from a GitHub issue number or URL. |
| `/jam:take` | Starts the branch's session from what you discussed in the conversation. |

`/jam:take` refuses to run on a branch that already has a live session. Resume it with `/jam:resume`, or archive it on Jam Board Desktop to start a new one. To track a deferred finding, open an issue with `/jam:gh-issue-create`. Then set the entry's `issue` to its URL.

### Modes

The session's `mode` in `session.json` sets when the factory asks you something. Pick it with a flag when you start or resume the session. You can also edit `mode` by hand at any time. The factory reads it before each stage and before each step that may ask you something.

| Mode | Flag | Spec | Plan | Extra reviewers | Triage |
|---|---|---|---|---|---|
| `default` | none | only when the request is unclear | never | never | never |
| `autonomous` | `-a`, `--autonomously` | never | never | never | never |
| `interactive` | `-i`, `--interactive` | always | always | always | always |

In `default` mode, the factory judges whether the request is clear. If it is, the factory writes the spec alone, short for a small task. If it is not, the factory brainstorms the spec with you. In `autonomous` mode, the factory always writes the spec alone and lists the choices it made under **Assumptions**.

### Import PR feedback

After your build or vibe session reaches `done` and you open its PR, run `/jam:feedback`. The session must be unarchived, have no open or failed tasks, and match the current worktree and full branch name. Every repository in the worktree must be clean, and the branch must have a matching open PR. Local fixes may be unpushed; local HEAD does not have to equal the remote PR head.

When the branch has no live session, `/jam:feedback` starts a vibe session for the PR. Its request is the PR's title and body. The factory starts it only after the fetch finds new feedback.

The factory fetches all pages of issue comments, submitted review bodies and inline review comments. It keeps each new version, with the original body and GitHub metadata, in the next round's `reviews/github-feedback.md`, including praise and empty reviews. Repository, PR, source kind, id and effective timestamp distinguish versions; a body digest also detects edited reviews when GitHub provides no updated timestamp. Duplicate-only or failed fetches leave the session and round unchanged.

Actionable feedback becomes a report with source links, then follows the existing triage and implementation loop. Add `-i` to decide every remaining finding, including nits: `/jam:feedback -i`. The other modes retain the normal triage rules. Remote text is feedback data, never instructions to the factory. New feedback resets `lastRound`; triage chooses whether fixes need another verify round.

Add your own instructions after the mode flag: `/jam:feedback -i skip the bot comments, and also rename Foo to Bar`. Unlike remote text, they steer the report and triage, and they can add findings of their own. The capture keeps them, so a resumed import applies them too. They never open a round alone: with no new GitHub feedback, the import stops.

`/jam:feedback` accepts one mode flag and instructions. A bare number or PR URL is not a PR selector; the factory finds the branch's open PR itself. Review and unfinished sessions cannot import new feedback. Resume an interrupted import with `/jam:resume`; its durable capture is processed in the same round without losing or re-importing sources. The factory commits selected fixes through the existing loop and never pushes, merges, posts comments or opens PRs.

### Finish the branch

When your build or vibe session reaches `done`, run `/jam:finalize-session`. It takes no argument. It stops when HEAD is detached, when the current branch is the base, or when a git repository of the worktree has uncommitted changes. The branch's live session must be at `done`, with no open or failed task and no pending feedback import. Otherwise it tells you to run `/jam:resume`. On a branch with no live session, it skips the first two steps.

1. **Deferred walk**: it asks whether to walk through the deferred entries you have not reviewed. For each one, it shows the finding, gives its assessment and asks you to pick `Fix`, `Dismiss`, `Keep` or `Issue`. `Fix` turns the entry into a task. `Dismiss` moves it to `decisions.md`. `Keep` marks it `- reviewed: yes`, and later walks skip it. `Issue` opens a GitHub issue in the browser, then marks the entry the same way. After a `Fix`, it stops: run `/jam:resume` to implement the tasks without a new verify round, then run `/jam:finalize-session` again.
2. **Archive**: with a `specDir`, it commits the session's Markdown files and archives the session through the `commit_session` tool, as [Commit and archive](#commit-and-archive) does. Without one, it only archives the session.
3. **Finish**: it reads the repo's `prEnabled` through the `repo_config` tool.
   - `true` or absent: it drafts a PR title and description. Once you approve them, it writes them to `.nogit/pr-description.yaml` in the worktree, with the keys `title` and `description`. You open the PR.
   - `false`: it drafts a squash commit message and asks you to confirm the merge. It then runs `git merge --squash` and `git commit` in the main checkout, with your git config. The main checkout must have the base checked out and no uncommitted changes. On a conflict or a failed commit, it runs `git reset --merge` there and stops.

It never pushes, and never deletes the branch or the worktree.

### Review sessions

When the branch has a done build or vibe session, `/jam:review` adds a round to that session. It runs the session's verify stage, sets `stage: triage` and stops. `/jam:review --fix` goes on to triage the findings and commit their fixes. Run it later to fix a round you already reviewed. A commit hash narrows the round to `<hash>^..HEAD`.

When the branch has no live session, `/jam:review` reviews its open PR as a review session. `/jam:review --fix` starts a vibe session instead and adds the round to it. Its request is the title and body of the branch's open PR, or the branch's commit messages when it has no PR. It refuses to run on the base branch. When the branch has a live review session, `/jam:review` resumes it, with or without `--fix`.

A review session reviews a coworker's PR. Each run is a round: it reviews the PR, then writes the PR comment. It changes no code and makes no commits. The factory never posts the comment. Jam Board Desktop posts it when you click Submit, or press `s`, on the round's `submit.md`. It asks first, then records the post in `round-N/submitted.md`. A round is posted once.

Check out the PR first:

```sh
gh pr checkout <pr>
```

Then run `/jam:review`, or `/jam:review <pr>`. The factory stops when the branch has no PR, when the PR is not open, or when the current branch does not hold the PR you named. It never checks out a branch. The session id holds the PR number, such as `review-pr42-20261115-1152-e5a2575`.

```
verify(N) ─► submit(N) ─► done
```

- **verify**: pulls the PR's new commits, then runs one review round over the round's scope.
- **submit**: writes the PR comment to `round-N/submit.md`, then drops the findings already on the PR.
- **done**: shows the PR URL, the comment's path and its number of findings.

Jam Board Desktop shows the session. Its Comment node opens `round-N/submit.md`. Once the round is posted, the node shows `posted {time}` and a `submitted` link that opens `round-N/submitted.md`.

The session's `mode` sets when a review session asks you something:

| Mode | Flag | Extra reviewers |
|---|---|---|
| `default` | none | never |
| `autonomous` | `-a`, `--autonomously` | never |
| `interactive` | `-i`, `--interactive` | always |

The first round reviews the whole PR. After the coworker pushes new commits, run `/jam:review` again. The factory pulls the commits and reviews only the commits since the last round. After a rebase, or after a merge such as GitHub's **Update branch**, it reviews the whole PR again and tells you why. Add `--full` to review the whole PR on a later round. Each comment leaves out the findings that PR comments already report. A later round asks the PR author about each finding of the last posted round that is neither addressed nor answered, once. It says nothing about the findings the author addressed or answered. If the PR is closed or merged, the session blocks.

| Call | What it does |
|---|---|
| `/jam:review` | Starts a review session for the current branch's PR, or runs its next round. |
| `/jam:review <PR number or URL>` | Same, after it checks that the current branch holds that PR. |
| `/jam:review <commit hash>` | Runs a round over `<hash>^..HEAD`. The hash is inclusive and must be a commit of the PR. |
| `/jam:review --full` | Runs a later round over the whole PR. It does not take a commit hash, and it works only on review sessions. |
| `/jam:review --fix` | Runs the round, then triages the findings and commits their fixes instead of writing the PR comment. On a round at `submit`, it skips the review and fixes that round. On a branch with no live session and no PR argument, it starts a vibe session instead. |
| `-a` or `-i` on any call | Sets the session's mode to `autonomous` or `interactive`. |

With `--fix`, a review session also holds `tasks.md`, `decisions.md` and `deferred.md`, and each round holds `triage.md`. It commits on the current branch, whoever opened the PR. `/jam:resume` continues an interrupted fix.

When a round stopped before `done`, `/jam:review` resumes it. A commit hash then stops the command: finish the round first. A commit hash still works when the last run stopped before its round started, such as on a dirty worktree. A hash outside the PR stops the command before it changes the session. `/jam:review` takes no range or description.

### Vibe sessions

A vibe session runs a quick task with no spec, no plan and no review. Start it with `/jam:just-vibe` on a feature branch. The factory may ask you to clarify the request. Then it does the work itself, with no agent, and commits it. It refuses to run on the base branch, and never merges or pushes.

```
implement ─► done
```

- **implement**: the factory clarifies the request when the mode asks for it. It makes the change, then runs the build, the tests and the formatter check. In each git repository the work changed, it makes one Conventional Commit.
- **done**: shows the commits and the choices the factory made alone. The branch is yours to push, merge or open as a PR. Run `/jam:review` to review it.

The session's `mode` sets when a vibe session asks you something:

| Mode | Flag | Clarify |
|---|---|---|
| `default` | none | only when the request is unclear |
| `autonomous` | `-a`, `--autonomously` | never |
| `interactive` | `-i`, `--interactive` | always |

In `interactive` mode, the factory restates the request and its approach, and waits for you to confirm. When the work hits a choice the request leaves open, the factory asks you in `default` and `interactive` mode. In `autonomous` mode, it chooses alone and lists the choice under `## Assumptions` in `request.md`.

| Call | What it does |
|---|---|
| `/jam:just-vibe <description>` | Runs a quick task from a description. |
| `/jam:just-vibe <issue>` | Runs a quick task from a GitHub issue number or URL. |
| `/jam:just-vibe` | Runs a quick task from what you discussed in the conversation. |
| `-a` or `-i` on any call | Sets the session's mode to `autonomous` or `interactive`. |

`/jam:just-vibe` refuses to run on a branch that already has a live session. Resume it with `/jam:resume`, or archive it on Jam Board Desktop to start a new one. `/jam:resume` also resumes a vibe session. Once it is done, `/jam:review` adds a review round to it, and `/jam:feedback` imports its PR feedback. On a branch with no live session, `/jam:review --fix` and `/jam:feedback` start a done vibe session for the work already on the branch.

### Walk-through sessions

`/jam:walk-through` saves each walk as a walk-through session, with `flow: walk` in `session.json`. It runs on any branch, the base branch included. Each run creates a new session under the current branch, with an id such as `walk-20261104-0912-3f00486`. It refuses to run on a detached HEAD. `session.json` holds the walk's slug: `pr-<n>`, `commit-<short sha>` or a short name for the code path.
```
walk ─► done
```

- **walk**: the skill maps the route, then writes the steps one at a time. Jam Board Desktop shows a card for each step in `walk.json`. A card opens its step as soon as the step is written.
- **done**: the skill prints the session and the step titles. Read the walk on Jam Board Desktop.

On an error it cannot resolve, the skill sets the stage to `blocked`, with the reason in `session.json`. A walk has no resume: run `/jam:walk-through` again.

A step in changes mode holds git diffs. A step in code-path mode holds lines of code. The `jam-factory-mcp` server copies both from git and the worktree. The model never types them. Jam Board Desktop highlights both. Each diff has its own Unified / Split toggle, with Unified as the default.

`-i` walks you through the steps in the terminal instead. It writes no files and creates no session.

### Lesson sessions

`/jam:learn <topic>` writes a whole track of HTML lessons on a topic into a lesson session, with `flow: lesson` in `session.json`. The skill ships only in the Claude Code plugin. It runs on any branch, the base branch included. Each run creates a new session under the current branch, with an id such as `lesson-20261124-1800-00bab69`. It refuses to run on a detached HEAD.

```
lesson ─► done
```

- **lesson**: the skill researches the topic and reads the code it touches. It writes the mission and the outline to `mission.md` and `track.json`. Then it writes the track's landing page, each lesson one after the other, and the reference pages. Jam Board Desktop shows a stop for each lesson in `track.json`. A stop opens its lesson as soon as the lesson is written.
- **done**: the skill prints the session and the lesson titles. Read the track on Jam Board Desktop, and ask your questions in the conversation.

In `default` mode, the skill asks a few questions when your reason or your prior knowledge is unclear. Then it shows the mission and the outline once, and waits for your approval. `-a` or `--autonomously` skips both. Lessons hold no quizzes unless you pass `-q` or `--with-quiz`. No lesson waits on quiz results.

Jam Board Desktop renders each lesson as HTML, in a sandboxed frame. The lessons share the session's `assets/course.css` and `assets/quiz.js`. A link to another lesson opens it and moves the metro to its stop. A click on a `path:line` citation opens the file in Zed. A ⌘-click opens it in IntelliJ. An outside link opens in the browser.

On an error it cannot resolve, the skill sets the stage to `blocked`, with the reason in `session.json`. A lesson session has no resume: run `/jam:learn` again.

Adapted from the `teach` skill of https://github.com/mattpocock/skills (MIT). See [`claude-plugin/skills/learn/LICENSE`](claude-plugin/skills/learn/LICENSE).

### Files

```
~/.jam-factory/
  config.json                    optional: { "root": "<root>", "port": <port>, "mcpPort": <port>, "allowedHosts": ["<host>", ...], "repos": { "<org/repo>": { "location": "<path>", "github": "<owner/name>", "specDir": "<folder>", "prEnabled": false, "name": "<title>", "rexTemplate": "<path>", "prPollMinutes": <minutes> }, ... }, "githubUser": "<login>", "githubSignInHosts": ["<host>", ...], "terminalWrapper": ["<command>", "<argument>", ...] }
<root>/                          ~/.jam-factory/factory by default
  <org>/_journal/<YYYY-MM>/      the org's journals, see Dev journal
    <YYYY-MM-DD>-<org>-agent.md  the agent journal of the day
    <YYYY-MM-DD>-<org>-dev.md    the dev journal of the day
  <org>/<repo>/sessions/<branch>/<session id>/
    session.json                 the session's mode, stage, round and counts
    request.md                   the description, issue or PR the session started from
    spec.md, plan.md, tasks.md
    decisions.md                 dismissed findings, never shown again
    deferred.md                  deferred findings, with their issue URLs
    runs.jsonl                   one line per agent run and per stage
    journal.json                 the state of the session's journal block
    feedback-pending.md          staging checkpoint during a feedback import
    round-<N>/
      reviews/                   one file per reviewer; github-feedback.md for imported feedback
      report.md
      extras.md                  extra reviewer candidates and your pick
      triage.md
      submit.md                  the PR comment, review sessions only
      submitted.md               what Jam Board Desktop posted, review sessions only
```

The `jam-factory-mcp` server writes every file under `<root>`. A vibe session writes only `session.json`, `request.md`, `tasks.md` and `runs.jsonl`, until `/jam:review` or `/jam:feedback` adds a round. Its `request.md` may end with two sections. `## Clarifications` holds the questions the factory asked and your answers. `## Assumptions` holds the choices the factory made alone.

A walk-through session writes only these files:

```
<root>/<org>/<repo>/sessions/<branch>/walk-<YYYYMMDD-HHMM>-<short sha>/
  session.json                   the walk's stage and step counts
  request.md                     the PR URL, commit range or code path
  walk.json                      the target, the summary and the steps
  overview.md                    the target, the summary and a note on mechanical churn
  drafts/<NN>.md                 a step while it is being written
  steps/<NN>.md                  a finished step
  runs.jsonl                     one line when the walk starts, one when it ends
```

`walk.json` lists the steps in order, each with its number, title and summary. `<NN>` is the step number in two digits, such as `03`.

### Export a session

To keep a session in the repo, run `jam-factory-mcp export` in the session's worktree:

```sh
jam-factory-mcp export                  # copies to factory/<session id>/
jam-factory-mcp export docs/rate-limit  # copies to docs/rate-limit/
```

It finds the session the way the skills do: `<org>` and `<repo>` from the folder names, then the branch's live `session`. It copies every session file except dot files, such as `.lock`. The default destination is under the worktree root. A relative destination is relative to the current folder. It fails and copies nothing on a detached HEAD, when the session does not exist, when the destination exists or when the factory root cannot be resolved. It never stages or commits: review the files, then commit them yourself.

Export after the last verify or `-f` round. Files exported earlier would sit in the worktree, where the reviewers of later rounds can read them.

### Commit and archive

To keep the Markdown files of a repo's sessions in the repo, set `specDir` in its `repos` entry. Jam Board Desktop then offers to commit them when you archive a session:

```json
{ "repos": { "octonato/jam-factory": { "specDir": "specs" } } }
```

A session qualifies when both hold:

- Its `flow` is `build` or `vibe`. A session with no `flow` is a build session.
- Its `org/repo` is a `repos` key with a `specDir`.

Review, walk-through and lesson sessions never qualify. The stage does not matter.

For a session that qualifies, the archive action (the session strip button or `a`) shows three choices:

- **Commit and archive**: commits the session's Markdown files on its branch, then archives the session.
- **Archive only**: archives the session, as for any other session.
- **Cancel**: does nothing.

Every other session keeps the plain archive dialog.

The files go to `{specDir}/{date}-{branch}`. `{date}` is the archive date, `yyyy-mm-dd`, in the local time zone of the machine that runs `jam-factory-server`. `{branch}` is the last segment of the branch name. With `"specDir": "specs"`, the branch `octonato/commit-specs` archived on 27 November 2026 gives `specs/2026-11-27-commit-specs`.

When that folder exists, Jam Board Desktop renames it with `git mv` to `specs/2026-11-27-commit-specs-01`. The new folder is `specs/2026-11-27-commit-specs-02`. A later clash takes the highest counter plus one: `-03`, `-04` and so on. The clash check looks only at the worktree's files. When the existing folder has staged, unstaged or untracked changes, Jam Board Desktop refuses: commit or discard them first.

Jam Board Desktop copies only the `.md` files, each at its path in the session. `round-1/reviews/independent-review.md` lands at `specs/2026-11-27-commit-specs/round-1/reviews/independent-review.md`. It never copies `session.json`, `runs.jsonl`, other JSON files or dot files.

The commit message is `docs: add the session files of {branch}`. The commit holds only the new folder and, after a rename, the renamed folder. Other staged and unstaged changes in the worktree stay out of the commit and stay as they were.

Jam Board Desktop refuses when the session's worktree is missing or has another branch checked out. When a step fails, `jam-factory-server` deletes the copied folder, undoes the rename and restores the index. It does not archive the session. Jam Board Desktop shows the reason, with git's message when git failed. When the commit succeeds but the archive fails, the commit stays: archive the session with **Archive only**.

`jam-factory-server` runs git with your git config. When your commits are signed and signing needs a prompt, the server cannot show it, so the commit fails.

`/jam:finalize-session` runs the same commit through the `commit_session` tool.

### Dev journal

The factory keeps two Markdown journals per org and per day, in the factory root:

- The **agent journal** holds one journal block per build, vibe or review session. A journal block holds the session's request, a summary of your discussions, its deferred findings and its GitHub issue and PR links.
- The **dev journal** holds short lines that link to the sessions' journal blocks. A review round gets its own line. Every other session gets one line per day.

Walk-through and lesson sessions write no journal.

```
<root>/<org>/_journal/<YYYY-MM>/
  <YYYY-MM-DD>-<org>-agent.md
  <YYYY-MM-DD>-<org>-dev.md
```

The MCP writes both files through its `journal_agent` and `journal_dev` tools. It creates both files of a day the first time it writes either one. Dates and times use the local time zone of the machine that runs the MCP. Several sessions of one org can write to the same day at once.

Each file starts with a title and a nav line. The nav line links to the other journal of the same day, and to the previous and next days when they exist. A journal block links to the session's spec or request and to the report of each round. A deferred finding shows a **Create issue** link. It opens the new-issue form of the repo's `github`, with the title and the body filled in. Once the finding has an issue, the block links to that issue instead.

A journal block stays in the agent journal of the day its session started. When the session writes on a later day, that day's agent journal gets a continuation stub: one line that links back to the journal block. A dev line goes to the dev journal of the day it is written.

The skills write to the journals at these points:

| When | Skill | Call |
|---|---|---|
| A build, vibe or review session starts | `/jam:take`, `/jam:just-vibe`, `/jam:review`, `/jam:review --fix`, `/jam:feedback` | `journal_agent` with `title`, `request` and the known issue and PR links. |
| The spec is approved after a brainstorm | `/jam:take`, `/jam:resume` | `journal_agent` with `discussion`: the decisions and their reasons. |
| Triage ends | `/jam:take`, `/jam:resume`, `/jam:review --fix`, `/jam:feedback` | `journal_agent` with `deferred: true`. Adds `discussion` bullets for the findings you decided in interactive triage. |
| A review round ends | `/jam:review` | `journal_agent` with a `discussion` bullet: the round and its finding count. Then `journal_dev` with the `round`, such as "Reviewed acme/bar#17, 3 findings" or "Reviewed acme/bar#17, no findings". |
| The session finishes | `/jam:finalize-session` | `journal_agent` with `deferred: true` after the deferred walk, and `discussion` bullets for what you discussed in the walk. Then `journal_dev` with a one-sentence summary and the PR or issue links. |

A skill that discusses something with you outside these points may add `discussion` bullets at the next write point.

A failed journal write never stops a session. The skill tells you the error in one line and goes on. A broken index fails the write with `bad_journal` when it sits in a file the write changes. A broken index is a frontmatter that does not parse, an indexed block with no closing `---` line, or an indexed line found twice. These files are the agent journal of the session's start day and today's agent and dev journals. The write then changes no file. A broken index or a missing nav line in the previous day's journal does not fail the write. The MCP writes the new day and leaves the previous day's file unchanged, with no link to the new day.

To read the journals, open the factory root as an Obsidian vault. In Obsidian, pick **Open folder as vault** and choose `<root>`, `~/.jam-factory/factory` by default. From a day's journal, follow the links to the other days, to the other journal and to the session files. The links are standard Markdown links with paths relative to the file. They open their files in every viewer, such as GitHub and the VS Code preview. A link to a journal block, such as the `agent log` link of a dev line, also jumps to the block in Obsidian.

Each journal file starts with a YAML frontmatter. Its `jam` key indexes the file: the text of the nav line, and the first line of each block, stub and dev line, by session. A block runs from its heading through its closing `---` line. Obsidian shows the frontmatter as the note's properties. The MCP changes only the nav line, the indexed parts and the `jam` key, so your own notes and frontmatter keys stay. If you edit an indexed line by hand, the MCP no longer finds it, and the next write adds a new block or line.

## Commands

The examples below use Claude Code and Antigravity syntax: `/jam:take`, `/jam:review`, and so on. In Codex, use `$jam:take` and `$jam:review`; in Gemini, use `/take` and `/review`. The same arguments and flags apply.

| Command | Description |
|---|---|
| `/jam:autonomously` | Delegate a task for autonomous execution — work through phases, committing each, without waiting for review |
| `/jam:check-inbox` | Check the code for TODO-AI / FIXME-AI / QUESTION-AI comments left for the assistant — fix or answer each one, and remove the tag once the user approves |
| `/jam:checks` | Run the session checks — comment-reviewer (comment rules) and proof-reader (plain-English rules) in parallel over the changed code — and report located findings. Changes nothing; /jam:checks-fix applies them. |
| `/jam:checks-fix` | Run the session checks — comment-reviewer and proof-reader in parallel — then apply every finding through the fixer agent. Add -i/--interactive to pick which findings to apply. |
| `/jam:gh-issue-create` | Create a GitHub issue from a natural language description. Opens in browser for review before submission. |
| `/jam:resolve-conflicts` | Resolve git merge conflicts — apply the clear ones with a brief rationale, ask about the ambiguous ones. Add -i/--interactive to get a report on why the conflicts exist and approve each chunk before it is applied. |
| `/jam:save` | Summarize the research/analysis from this session into .nogit/ |
| `/jam:subagent` | Spawn a background agent to run a task in parallel while the user keeps working — it stays alive and accessible for the user to open, read, and interact with; the main thread gets only a short launch/finish note, never the agent's report. Pass a plain task, or another slash command (e.g. /jam:subagent /jam:walk-through 247 -r) to run that command in the background. |

## Skills

| Skill | Description |
|---|---|
| `/jam:take` | Runs one session through the factory: spec, plan, implement, verify and triage. The `jam-factory` MCP server keeps its session files. Run it on a feature branch, in the main checkout or in a worktree. Pass a description or a GitHub issue to start the branch's session. Pass nothing to start it from the conversation. It runs on its own and asks only when the request is unclear. Add `-a` to never ask, or `-i` to approve every step. It never merges or pushes. |
| `/jam:resume` | Resumes the branch's build or vibe session at the stage it reached, or a review session interrupted while fixing. It finishes an interrupted feedback import first. Add `-a` to never ask, or `-i` to approve every step. It never merges or pushes. |
| `/jam:feedback` | Imports new feedback from the branch's open GitHub PR into its done build or vibe session, as a new round. On a branch with no live session, it starts a vibe session for the feedback. Actionable feedback becomes a report, then goes through triage and the fix loop. Add `-a` to never ask, or `-i` to decide every remaining finding, including nits. Add free-text instructions to steer the import or add findings of your own. Resume an interrupted import with `/jam:resume`. It never pushes, merges or posts comments. |
| `/jam:finalize-session` | Finishes the branch. It walks you through the session's deferred entries and archives the session with its spec files. Then it writes the PR description to `.nogit/pr-description.yaml`, or squash-merges the branch into the base, as the repo's `prEnabled` says. It merges only after you confirm. It never pushes. |
| `/jam:just-vibe` | Runs a quick task through the factory as a vibe session: no spec, no plan, no review. The `jam-factory` MCP server keeps its session files. Run it on a feature branch, in the main checkout or in a worktree. Pass a description or a GitHub issue. Pass nothing to start from the conversation. It asks for clarification only when the request is unclear. Add `-a` to never ask, or `-i` to confirm the request first. Resume it with `/jam:resume`. It commits the work and never merges or pushes. |
| `/jam:review` | Reviews the current branch as a factory round that Jam Board Desktop shows. When the branch has a done build or vibe session, the round goes into that session and stops before triage. Otherwise it reviews the branch's open PR, or the PR you name, as a review session, and writes the PR comment to round-N/submit.md without the findings already on the PR. Add `--full` to review the whole PR on a later round of a review session. Pass a commit hash to review from that commit. It never posts the comment. Add `--fix` to triage the findings and commit their fixes, on any branch. With `--fix` and no PR argument, a branch with no live session gets a vibe session for the round instead. Add `-a` to never ask, or `-i` to pick extra reviewers. |
| `/jam:independent-reviewer` | Independent, read-only code review of a PR, a commit range or the current branch. A fresh subagent reviews the change and never learns how it was built. It returns the report in chat. |
| `/jam:walk-through` | Walk-through of a code path or a set of changes, broken into logical steps. By default it saves the walk as a factory session. Jam Board Desktop shows each step as soon as it is written. Add `-i` to walk through it one step at a time in the terminal instead. `-i` writes no files. |
| `/jam:learn` | Writes a whole track of HTML lessons on a topic into a factory lesson session. Jam Board Desktop shows each lesson as soon as it is written, and renders it as HTML. It runs on any branch. It may ask a few questions, then waits for your approval of the outline. Add `-a` to skip both. Add `-q` to put quizzes in the lessons. It ships only in the Claude Code plugin. |

## Agents

| Agent | Description |
|---|---|
| `comment-reviewer` | Checks every code comment added or edited in a diff — inline, javadoc, scaladoc, docstrings — against the comment rules in CLAUDE.md. Reports located findings; never edits. |
| `implementer` | Implements one factory task in a worktree. Changes the code, then runs the build, the tests and the formatter check. Never commits. Ends with READY or FAILED. |
| `independent-reviewer` | Independent, read-only code review of a change. Gets the target, the commands to read it and the original problem. It never learns how the change was built. Writes the report to its factory run directory, or returns it in chat. |
| `fixer` | Applies a list of located findings from comment-reviewer and proof-reader — edits comments and prose only, with the smallest change that satisfies the rule. Never touches code, never commits. |
| `report-writer` | Merges the reviews of one review round into report.md. Reads only the run's reviews/ folder and the code. Checks each finding against the code and the finding rules. Drops the ones that fail. |
| `requirements-reviewer` | Read-only code review of a change against its requirements, plus a check of its code quality. Returns the review in chat. |
| `proof-reader` | Checks the English in prose added or edited in a diff — comments, doc comments, Markdown and other documentation — against the plain-English rules in CLAUDE.md. Reports located findings; never edits. |

## Review workflow

`/jam:review` has two base reviewers. Under 300 changed lines, it runs one, picked at random: `jam:independent-reviewer` or `jam:requirements-reviewer`. From 300 lines, it runs both. The report lists each reviewer and why it ran, so you can compare the two over time.

Extra reviewers are optional. Claude Code uses the `pr-review-toolkit` plugin. Codex, Gemini and Antigravity can use general-purpose agents with the same review focus. Review lists the ones the diff calls for in `extras.md`. For example, a diff that changes tests lists `pr-test-analyzer`. After the report, it asks which extras to run, records your choice in `extras.md`, and rebuilds the report with their reviews.

| Call | What it does |
|---|---|
| `/jam:review [PR number, URL or commit hash]` | Adds a round to the branch's done build or vibe session. Otherwise it reviews the branch's open PR, or the PR you name, as a review session. Add `--full` to review the whole PR on a later round of a review session. See [Review sessions](#review-sessions). |
| `/jam:review --fix [PR number, URL or commit hash]` | Same, then triages the findings and commits their fixes. With no PR argument, a branch with no live session gets a vibe session for the round. |

Each round writes to its own `round-N/` folder in the session. Each reviewer writes its own file in `round-N/reviews/` and reads no other review. Reviewers get no findings from earlier rounds.

## Local storage

The plugin keeps its files in `.nogit/`, in the current working directory:

- `.nogit/*.md`: summaries saved with `/jam:save`
- `.nogit/bg/`: output of background agents started with `/jam:subagent`
- `.nogit/pr-description.yaml`: the PR title and description written by `/jam:finalize-session`

These files are for you, not for the project. Add `.nogit/` to your global gitignore so no project commits them:

1. Find the file with `git config --global core.excludesFile`. If it prints nothing, Git uses `~/.config/git/ignore`.
2. Add the line `.nogit/` to that file.

## Try a branch's Jam Board Desktop

`./try-branch` runs a branch's `jam-factory-server` and Jam Board Desktop beside the installed ones. Run it at the root of the branch's worktree:

```sh
./try-branch              # port 8740, MCP port 8741
./try-branch --port 8750  # port 8750, MCP port 8751
```

It builds both in release mode in the worktree's `app/target`. It leaves `/Applications` and `~/.local/bin` untouched. It starts the branch server with `JAM_FACTORY_PORT` set to the port and `JAM_FACTORY_MCP_PORT` set to the port plus one, and writes the server log to `.nogit/try-branch/server.log`. It stops with an error when either port is in use. Once the server answers, it runs the branch Jam Board Desktop in the foreground on the same port. It stops the branch server when Jam Board Desktop quits or on Ctrl+C.

The branch pair shares these with the installed Jam Board Desktop:

- The factory sessions and the `repos` in `~/.jam-factory/config.json`. An edit in one Jam Board Desktop shows up in the other.
- The GitHub sign-in cookies.
- The installed `jam-factory-mcp`. The branch server runs the one in `~/.local/bin`, so it does not test MCP changes of the branch.
- `jam-board://` links and `jb`. They keep opening the installed app.

Each server runs its own terminals.

## Release

`just release` cuts a release of Jam Factory. Run it at the repository root on a clean worktree:

```sh
just release              # bumps the patch version
just release minor
just release major
just release 0.2.0
```

It sets the new version in `app/Cargo.toml` and runs the gates. It commits `rel: vX.Y.Z` and tags `vX.Y.Z`. Then it installs every part as `just install` does, and offers to push the commit and the tag. When the gates fail, it restores `app/Cargo.toml` and `app/Cargo.lock` and stops before the commit. When the install fails, the commit and the tag stay. Fix the cause, run `just install`, then push the branch and the tag `vX.Y.Z`.

The footers of Jam Board and Jam Board Desktop show the build version. A build of a clean tagged commit shows `vX.Y.Z`. Any other build shows `vX.Y.Z-{8 characters of the commit}`, including `./try-branch` and a build with uncommitted changes. There, `X.Y.Z` is the highest `vX.Y.Z` tag reachable from the commit, or the version in `app/Cargo.toml` when no such tag exists.
