# Deferred: session-20261213-0931-ce1d6b0

### E3: Two blocks with one heading share one anchor
- round: 1 (F9)
- location: app/store/src/journal/render.rs:56
- issue: none

`heading` holds the repo, the branch and the title, with no session id. Two sessions with the same repo, branch and title on the same day get the same heading, such as a review session archived and restarted for the same PR. Every stub and `[agent log]` link then lands on the first block.

**Suggested fix:** Add a short suffix to the heading when the file already holds a block with that heading, or accept this edge.

### E4: The README says GitHub and VS Code follow the links, but the anchors use the Obsidian format
- round: 1 (F10)
- location: README.md:780
- issue: none

The anchors are `#Heading%20Text`. GitHub and the VS Code preview slug a heading as `heading-text`, so these links open the file and do not jump to the block.

**Suggested fix:** Say that the links open the files in every viewer and that the jump to a block works in Obsidian. T11 rewords this sentence.
