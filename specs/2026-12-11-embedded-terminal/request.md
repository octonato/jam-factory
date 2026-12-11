# Request: session-20261211-1941-ef89e25

- source: conversation

Implement reusable Rex session templates when Jam Board TUI creates a session for a worktree. The earlier exploration of embedding Rex in a modal was abandoned. Keep the existing behavior of opening the created or reused session in Rex.app.

A template describes terminal blocks, nested splits, and floating terminal blocks, including the commands they run. Template definitions are shared files, not definitions owned by individual repositories. A repo configuration references a template file by an absolute path or a path relative to ~/Sources; multiple org/repos can reference the same file. Each new block starts in the selected worktree, while selection of the template comes from that worktree's configured main checkout.

After setup finishes, keyboard focus (the cursor) must be on the specific pane named by the template, including when that pane is in a floating layer. Existing sessions keep their running programs and current layout when reopened. Repositories without a template retain the current single-shell behavior.

User's latest clarification:

> the template won't be per main repo, I might use the same template for different org/repos. So insteand, the config should get a absolute path or relative to ~/Sources.
>
> One important thing, once it setup the 'environment', I want the cursor on a specific pane

Use the existing factory skill's default build workflow. Do not push, merge, or open a PR. Do not change the user's working Rex configuration or live sessions as part of implementation tests.
