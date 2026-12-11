# Request: session-20261211-1858-ef89e25

- source: description

the cause is change signature
and I want to take the opportunity to change the binaries names
- jam-board will become jam-board-desktop
- jam-board-tui will become jam-board 

We need to adapt the reamde and glossary accordingly. In the feature, when if I say the 'board' I mean the TUI one. If I want to mention the desktop one, I will board GUI or board desktop

## Context

Earlier in the conversation: Jam Board's GitHub tab loses its Okta sign-in after each reinstall. `just install` builds the app with `cargo tauri build --bundles app` and no signing identity, so every build gets a new ad-hoc code signature. macOS then treats each build as a new app. The user confirmed that the changing signature is the cause. The fix is to sign the bundle with a stable identity, such as a self-signed certificate set through `bundle.macOS.signingIdentity` or `APPLE_SIGNING_IDENTITY`.

## Clarifications

- Q: Which identity signs the desktop app bundle? A: `deploy-board` reads `JAM_BOARD_SIGNING_IDENTITY`, with the default name "Jam Board Dev". A new `just create-signing-cert` recipe makes a self-signed code-signing certificate in the login keychain. Without the certificate, install fails with a message that names the recipe.
- Q: How far does the rename go? A: Rename the binaries, their Cargo packages (src-tauri → `jam-board-desktop`, tui → `jam-board`) and the app bundle (`Jam Board.app` → `Jam Board Desktop.app`). Keep the bundle id `io.cavalcanti.jam-board`, the `jam-board://` URL scheme and `jam-board-core`.
- Q: How do the glossary and README name the two apps? A: "Jam Board" (alias: board) is the TUI. "Jam Board Desktop" (aliases: board GUI, board desktop) is the desktop app. Rewrite every "Jam Board" that means the desktop app, and every "Jam Board TUI".

## Assumptions

- In-app text keeps the name "Jam Board": the dashboard title and header, the window title, the "Jam Board Window" menu item and the server's messages. User-facing names outside the app say Jam Board Desktop: `jb`'s usage and errors, the iTerm permission prompt and the log prefix `jam-board-desktop:`.
- Every install removes `/Applications/Jam Board.app` and `~/.local/bin/jam-board-tui`, the old names. Two installed bundles would both claim the `jam-board://` scheme.
- `create-signing-cert` builds the certificate with `openssl` and legacy PKCS#12 algorithms, which `security import` reads. It trusts the certificate for code signing with `security add-trusted-cert`, which asks for the password.
- The section "Try a branch's board" becomes "Try a branch's Jam Board Desktop", since "board" now means the terminal app.
- Test fixtures that use "Jam Board TUI" as a PR title stay.
- The desktop crate and the macOS-only recipe steps were not built or run: this session runs on Linux, where `RunEvent::Opened` does not exist. The TUI, `jb`, core and server crates pass their tests, clippy and `cargo fmt --check`. The `openssl` steps of `create-signing-cert` were run on OpenSSL 3.
