# Dismissed: session-20261216-1847-3a7e2af

### D1: Should the citation links still open editors?
- round: 1 (Q3)
- location: app/core/dashboard/dashboard.html:2979

A click on a `path:line` citation opens Zed, and a ⌘-click opens IntelliJ, in session files and lessons. The requirement lists "editor launchers" among what leaves the page.

**Reason:** opening a citation in Zed or IntelliJ is still useful. Keep the links.

### D2: ⌘o on a detached-HEAD row shows the `gh` error
- round: 1 (Q5)
- location: app/tui/src/app.rs:1006

⌘o on a detached-HEAD row shows the `gh` error as the notice, not "{branch} has no open PR".

**Reason:** the `gh` error notice is fine.

### D3: `o` and `jb` open a new browser tab each time
- round: 1 (Q6)
- location: app/tui/src/actions.rs

Each `o` in the TUI and each `jb` run opens a new browser tab, not the tab that already shows the page.

**Reason:** reusing a tab would need Jam Board to know which browser runs the page. Not worth it.
