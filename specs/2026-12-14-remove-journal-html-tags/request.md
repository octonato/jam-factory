# Request: session-20261214-1823-a80248f

- source: description

we need to find another way to insert metadata in the journal pages. 

the html comments like "
<!-- jam:entry jam-factory/board-desktop-load-page/session-20261214-1806-e2b7e0c -->"  are being displayed in Obsidian

Does Obsidian works with frontmatter?

## Clarifications

- Q: How should the server find each session's block and dev line instead of the HTML comment markers?
  A: Frontmatter index. The YAML frontmatter maps each session key to the text of its anchor line: the block's `## heading`, the stub line, the dev line. A block runs from its heading to its closing `---`. The body holds no markers.
- Q: How should the server parse the YAML frontmatter?
  A: Add a YAML crate, `serde_norway`. It accepts any valid YAML, whoever wrote it, and keeps keys the server does not own.
- Q: What should the server do with journal files that still hold the HTML comment markers?
  A: Ignore them. The server does not migrate old files.

## Assumptions

- Each anchor line appears once in its file. A new block or line whose first line the file already holds fails with `bad_journal`, and so does an indexed line found twice.
- The renderer drops a request that is `---` and the `---` lines of a deferred problem, so an agent block holds one closing `---` line.
- The `jam` key accepts only `nav`, `entries`, `stubs` and `dev`. Another key under it fails with `bad_journal`.
- The renderer still strips `<!--` and `-->` from session text.
- The dashboard tests did not run, since this machine has no Node. `jam-board-desktop` does not build on Linux, so clippy and the tests ran with the rest of the workspace.
