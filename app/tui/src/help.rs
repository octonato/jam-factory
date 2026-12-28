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

//! The help page: every key of the TUI, grouped by where it works.

/// A section of the help page: its title and its keys, each with what it does.
pub struct Section {
    pub title: &'static str,
    pub keys: &'static [(&'static str, &'static str)],
}

/// The sections of the help page.
pub const SECTIONS: [Section; 8] = [
    Section {
        title: "Board",
        keys: &[
            ("?", "Show this help"),
            ("1 2", "Focus the Worktrees or Repos pane"),
            ("3", "Focus pane 3"),
            ("↑ ↓ k j", "Move the selection"),
            ("/", "Filter the Worktrees pane"),
            (
                "⌘r",
                "List the PRs of every repo now, or the shown repo's issues on the Issues tab",
            ),
            ("q", "Quit"),
            ("ctrl+c", "Quit"),
        ],
    },
    Section {
        title: "Worktree row",
        keys: &[
            ("enter", "Open its Rex session"),
            ("e", "Open in Zed"),
            ("i", "Open in IntelliJ"),
            ("g", "Run lazygit"),
            ("f", "Open a shell in it, in a Rex floating pane"),
            ("o", "Open the branch's PR on GitHub"),
            ("⌘o", "Open its Jam Board page in the browser"),
            (
                "r",
                "Run /jam:review in a new tab of its Rex session, or in a new session",
            ),
            (
                "c",
                "Run Claude in a new tab of its Rex session, or in a new session",
            ),
            ("R", "Fetch the upstream and compare the branch with it"),
            (
                "t",
                "Create a child worktree from its branch and open its Rex session",
            ),
            ("d", "Delete the worktree and its branch"),
            (
                "⌘d",
                "Delete its agent state files, to clear a stray agent mark",
            ),
            ("h", "Hide the worktree, or unhide a hidden one"),
            ("H", "Show or hide the hidden worktrees and repos"),
            (
                "a",
                "Show only the worktrees with an agentic session, or show all again",
            ),
            (
                "w",
                "Show only the worktrees with a Rex session, or show all again",
            ),
            (
                "esc",
                "Dismiss the action mark, but not the magenta mark of a review to submit",
            ),
        ],
    },
    Section {
        title: "Main line",
        keys: &[
            ("enter", "Focus pane 3 and list its active tab"),
            ("esc", "Dismiss the new PR mark, in the Repos pane"),
            ("t", "Create a worktree and open its Rex session"),
            (
                "f",
                "Open a shell in the main checkout, in a Rex floating pane",
            ),
            ("o", "Open the repo on GitHub"),
            ("⌘o", "Open its Jam Board page in the browser"),
            (
                "h",
                "Hide the repo, or unhide a hidden one, in the Repos pane",
            ),
            ("H", "Show or hide the hidden worktrees and repos"),
        ],
    },
    Section {
        title: "Pane 3",
        keys: &[("[ ]", "Show the previous or next tab")],
    },
    Section {
        title: "PRs tab",
        keys: &[
            ("↑ ↓ k j", "Select a PR"),
            ("c", "Check out the PR and open its Rex session"),
            ("r", "Check out the PR and run /jam:review in it"),
            ("o", "Open the PR on GitHub"),
            ("⌘o", "Open its Jam Board page in the browser"),
            ("/", "Filter the PRs"),
            ("esc", "Remove the filter"),
        ],
    },
    Section {
        title: "Issues tab",
        keys: &[
            ("↑ ↓ k j", "Select an issue"),
            ("enter", "Open the issue in the issue modal"),
            ("o", "Open the issue on GitHub"),
            (
                "t",
                "Create a worktree for the issue and open its Rex session",
            ),
            ("/", "Filter the issues"),
            ("esc", "Remove the filter"),
        ],
    },
    Section {
        title: "Issue modal",
        keys: &[
            ("↑ ↓ k j", "Scroll the description"),
            ("o", "Open the issue on GitHub"),
            ("esc", "Close the issue modal"),
        ],
    },
    Section {
        title: "Filter",
        keys: &[
            ("enter", "Apply the filter"),
            ("esc", "Remove the filter, typed or applied"),
            ("backspace", "Delete the last character"),
            ("↑ ↓", "Move the selection while typing"),
        ],
    },
];

/// The lines the frame keeps around the help page: the two borders and the footer.
const FRAME_LINES: u16 = 3;

/// The open help page, scrolled to its line `top`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Help {
    top: usize,
}

impl Help {
    /// The first line the help page shows.
    pub fn top(self) -> usize {
        self.top
    }

    /// Moves the first shown line by `delta` and stops when the last line shows on a frame `height` lines high.
    pub fn scroll(&mut self, delta: isize, height: u16) {
        let last = line_count() - shown(height);

        self.top = self.top.saturating_add_signed(delta).min(last);
    }
}

/// The lines of the help page: each section title, its keys and a blank line between sections.
pub fn line_count() -> usize {
    let keys: usize = SECTIONS.iter().map(|section| section.keys.len()).sum();

    keys + SECTIONS.len() * 2 - 1
}

/// The lines of the help page a frame `height` lines high shows.
pub fn shown(height: u16) -> usize {
    line_count().min(usize::from(height.saturating_sub(FRAME_LINES)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn line_count_holds_titles_keys_and_blank_lines() {
        assert_eq!(line_count(), 55 + 8 + 7);
    }

    #[test]
    fn a_tall_frame_shows_every_line_and_does_not_scroll() {
        let mut help = Help::default();

        assert_eq!(shown(100), line_count());

        help.scroll(5, 100);

        assert_eq!(help.top(), 0);
    }

    #[test]
    fn a_short_frame_scrolls_until_the_last_line_shows() {
        let mut help = Help::default();

        assert_eq!(shown(13), 10);

        help.scroll(1, 13);
        assert_eq!(help.top(), 1);

        help.scroll(100, 13);
        assert_eq!(help.top(), line_count() - 10);

        help.scroll(-100, 13);
        assert_eq!(help.top(), 0);
    }

    #[test]
    fn a_taller_frame_moves_the_top_back_on_the_next_scroll() {
        let mut help = Help::default();
        help.scroll(100, 13);

        help.scroll(0, 23);

        assert_eq!(help.top(), line_count() - 20);
    }
}
