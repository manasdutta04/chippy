# Chippy

A small clipboard app for macOS and Windows: copy on one laptop, paste on the other, with no account. The full brief is [docs/SPEC.md](docs/SPEC.md). Choices made along the way are in [docs/DECISIONS.md](docs/DECISIONS.md).

When two choices conflict, prefer in this order: privacy, reliability, speed, polish, features.

## Commands

| Command                                 | What it does                                             |
| --------------------------------------- | -------------------------------------------------------- |
| `npm install`                           | Install the UI toolchain                                 |
| `npm run dev`                           | UI with a mock core at http://localhost:5173             |
| `npm run check`                         | UI checks. Must pass before a commit                     |
| `npm run check:core`                    | Rust format, clippy and tests. Must pass before a commit |
| `npm run tauri dev`                     | The tray app                                             |
| `npm run tauri build -- --bundles nsis` | The Windows installer                                    |
| `npm run demo`                          | A second laptop to pair with, at http://localhost:5188   |
| `npm test`                              | UI tests only                                            |
| `npm run format`                        | Format all files                                         |

Pages in development: `/` is the panel, `/settings.html` is the settings window and `/gallery.html` shows every state in both themes. The gallery takes `?only=offline,paused&theme=dark` for screenshots.

## Where things are

The tray app syncs text and has three windows (M4), each with its own part of the contract in `src/core/types.ts`: the panel (`PanelCore`), which pastes into the app in use on Windows only, "Add a laptop" (`PairingCore`), which opens by itself on the first start, and settings (`SettingsCore`). The mock in `src/dev/` has all three at once. Updates and diagnostics are not built, and the settings leave them out.

```
crates/chippy-core/       which clip wins, history, echoes, ignored apps, what a clip looks like; no OS or network code
crates/chippy-clipboard/  watches and writes the clipboard on macOS and Windows
crates/chippy-net/        connections, wire format, pairing
crates/chippy-sync/       joins clipboard and network
src-tauri/                tray app: the three windows, saved settings, pasting, flavours, shortcut
src-tauri/shapes/         what each window is sent, as files that both sides test against

src/core/      contract with the core, formatting, clock, theme
src/panel/     the panel: chips, notices, keyboard, full text
src/pairing/   the window for adding a laptop
src/settings/  settings window
src/ui/        icons, flavour bar, shared controls
src/styles/    design tokens and base styles
src/dev/       mock core, scenarios and gallery; never shipped
```

## Conventions

- Tests must never touch the clipboard of the person running them. Use `station::leave_the_users_clipboard()` on Windows.
- Time in the core is `clock::now()`, which counts through sleep. `Instant` does not on macOS.
- Changing the wire format means changing `docs/PROTOCOL.md` too.
- What stays private is decided by `Rules` in `chippy-core`, on the clipboard thread, before any text is read.
- Do not wait for the main thread while holding a lock. Tauri makes menus on it, and menu clicks run there.
- The log says what happened, never content, names, apps, addresses or keys. Only Chippy's own crates are logged.
- The UI holds previews and IDs only. It asks for full text with `readClip` and drops it when the preview closes. Secrets have no preview at all.
- Colours come from `src/styles/tokens.css`. A test fails if a component has a raw colour or a pair misses AA contrast.
- Flavours only ever mark which laptop something belongs to, always next to its name.
- A window can only call commands listed in `src-tauri/build.rs` and allowed in `src-tauri/capabilities/`.
- What a window is sent must match on both sides: `PairingState`, `PanelState` and `SettingsState` in TypeScript, and `View` in `pairing.rs`, `panel.rs` and `settings.rs`. Change the file in `src-tauri/shapes/` with them. So must the code alphabet in `pairing-code.ts` and `code.rs`.
- Settings are saved through `prefs::change`, which also tells everything that shows or uses them.
- The panel's window is hidden, never closed, and its page is kept up to date while hidden. Nothing may hold the panel's lock while it calls into a window.
- A test that needs the keyboard or the front of the screen must not run while someone uses the laptop. Send key events to the page instead.
- New visual states get a scenario in `src/dev/scenarios.ts` and an entry in the gallery.
- UI text is plain, short, sentence case. Never "peer", "node" or "relay".

## Rules that always apply

- Clipboard content never appears in logs, tests with real data, analytics or crash reports.
- No feature outside section 1 of the spec without asking.
- No new dependency without a reason in `docs/DECISIONS.md`.
- No `unwrap()` or `expect()` on input, network or OS results.
- Every bug fix comes with a test that would have caught it, where possible.
- Before each commit, run formatting, `clippy` with warnings as errors, type checking, and Rust and UI tests.
- Do not add a licence, publish a release or buy or configure a paid service without asking.
- Never say something works on an operating system it has not been run on.
