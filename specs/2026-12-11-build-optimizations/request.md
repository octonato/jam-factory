# Request: session-20261211-2103-2fce1a9

- source: description

I find the build extremely slow
it compiles lots of libraries and it doesn't seem to do it in parallel

Lot to ways to speed up the build

## Clarifications

- Q: What should happen to the `just clean` step at the end of the install recipes?
  A: Drop it. Keep `target/` between installs.
- Q: Which release profile should the installed binaries use?
  A: Thin LTO with the default codegen units.
- Q: Which other build changes should the session make?
  A: All four: build the four release binaries in one `cargo build` call, unify shared dependency features in `[workspace.dependencies]`, cut dev-profile debug info, and measure with `cargo build --timings` before and after.
- Q: Cargo 1.95 has no stable workspace feature unification, and hand-unifying would pull the rmcp server into jb, jam-board and jam-factory-server. How should features be unified?
  A: Joint build only. Every deploy recipe runs one `cargo build --release` for the four binaries. Crate manifests stay as they are.

## Assumptions

- `jam-board-desktop` does not compile on Linux: `src-tauri/src/main.rs:42` uses the macOS-only `tauri::RunEvent::Opened`. The measurements and the checks leave it out, and the session does not fix it.
- `try-branch` already builds in one cargo call, so it stays as it is.
- `node` is missing on the test machine, so the dashboard JS tests did not run. The change touches no JS.
