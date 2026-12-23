# Request: session-20261223-1740-c1db428

- source: description

Stop writting to .nogit. Instead, all untracked files should go do .jam-factory
And we must ensure taht .jam-factory is automatically git ignored

## Assumptions

- Git ignores the folder through a `.jam-factory/.gitignore` that holds `*`, as the server and the Claude hook already do. An existing `.gitignore` stays as it is.
- `/jam:save` and `/jam:subagent` still write relative to the current working directory.
- The rules that kept reviewers and commits away from `.nogit/` now name `.jam-factory/` only.
- Existing `.nogit/` folders are not moved, and the old session files in `specs/` keep their `.nogit/` mentions.
