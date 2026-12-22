# Chippy

A small clipboard app for macOS and Windows: copy on one laptop, paste on the other, with no account. The full brief is [docs/SPEC.md](docs/SPEC.md). Choices made along the way are in [docs/DECISIONS.md](docs/DECISIONS.md).

When two choices conflict, prefer in this order: privacy, reliability, speed, polish, features.

## Commands

| Command          | What it does                                 |
| ---------------- | -------------------------------------------- |
| `npm install`    | Install the UI toolchain                     |
| `npm run dev`    | UI with a mock core at http://localhost:5173 |
| `npm run check`  | Everything that must pass before a commit    |
| `npm test`       | UI tests only                                |
| `npm run format` | Format all files                             |

Pages in development: `/` is the panel, `/settings.html` is the settings window and `/gallery.html` shows every state in both themes. The gallery takes `?only=offline,paused&theme=dark` for screenshots.

## Where things are

There is no Rust code yet. The UI is built first against `Core` in `src/core/types.ts`, the contract the Rust core will implement.

```
src/core/      contract with the core, formatting, clock, theme
src/panel/     the panel: chips, notices, keyboard, full text
src/pairing/   pairing screens, shown inside the panel
src/settings/  settings window
src/ui/        icons, flavour bar, shared controls
src/styles/    design tokens and base styles
src/dev/       mock core, scenarios and gallery; never shipped
```

## Conventions

- The UI holds previews and IDs only. It asks for full text with `readClip` and drops it when the preview closes. Secrets have no preview at all.
- Colours come from `src/styles/tokens.css`. A test fails if a component has a raw colour or a pair misses AA contrast.
- Flavours only ever mark which laptop something belongs to, always next to its name.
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
