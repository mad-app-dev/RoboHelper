# RoboHelper

Tray application running AI actions on selected text or on a region of the screen.

## Rules

- Everything written into the repository is in English: code, comments, commit messages.
  The Russian message bundle is the exception.
- The repository is public: no names of machines or people, no local paths, addresses or
  keys.
- The AI protocols and services belong to the `ai-bridge` crate, which has its own
  repository and is used by other projects too. Do not add them here.
- No `unwrap` or `expect` in code that runs. Keep `unsafe` to the platform layer.
- Before handing over: `cargo fmt --all`, `cargo clippy --all-targets -- -D warnings`,
  `cargo test`.

## Layout

- `crates/robo-core` - everything that needs no screen, network or operating system. New
  decisions go here, with tests.
- `crates/robo-helper` - the program: `app` (state and windows), `ui` (window contents),
  `platform` (one file per system behind one set of functions), `worker` (clipboard and
  keystrokes), `monitor` (global input).

Window contents do not act on the world themselves: they push a `Command`, which `app`
carries out.

## Things that are easy to get wrong

- Desktop coordinates are pixels on Windows and X11 and points on macOS.
- The global hook must return quickly: it only queues events.
- Keystrokes the program sends are marked so that its own hook ignores them.
- Both message bundles must have the same keys; a test checks it.
- Button and settings JSON field names are the stored format.
- A change that depends on `ai-bridge` needs `cargo update -p ai-bridge`.
