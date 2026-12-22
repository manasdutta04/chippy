# Chippy: build brief

You are building **Chippy**, a small clipboard app for macOS and Windows. It lives in the macOS menu bar and the Windows system tray.

**The promise:** copy on one laptop, paste on the other, every time, on any network, with no account.

When two choices conflict, prefer in this order: privacy, reliability, speed, polish, features.

---

## 0. How to work

1. Look at what is already in this repo before creating anything. Keep existing work.
2. Save this file as `docs/SPEC.md`. Create a short `CLAUDE.md` with the commands, architecture summary, conventions and the rules in section 9, pointing to the spec.
3. Build one milestone at a time (section 8). At the end of each, run the checks, commit, tell me exactly what to test on each laptop, then **stop and wait**.
4. Check the current official docs for Tauri, iroh and every plugin before using them. Do not rely on remembered APIs. Pin the versions you choose.
5. Never say something works on an operating system you have not run it on. List it as "needs testing on macOS" or "needs testing on Windows".
6. Make small decisions yourself and record them in `docs/DECISIONS.md`. Ask me only when a choice affects privacy, cost or the promise above.
7. If part of this brief turns out to be impossible or a bad idea, say so and propose an alternative. Do not quietly drop it.

---

## 1. Scope

### Version 1
- Automatic two-way sync of text and links between paired laptops
- Works on the same Wi-Fi, including with no internet, and across different networks
- History of the last 6 clips
- Panel opened from the tray icon or a global shortcut
- Paste a clip with one key
- Pairing with a short code, with no account
- Pause, start at login, light and dark themes

### Later, do not build yet
Images, files, pinned clips, phones, Linux, browser extension, teams, search, clip editing, AI features.

Keep the clip format extensible so images can be added without breaking older versions.

---

## 2. Main flows

**Everyday sync.** I copy text on Windows. It becomes the current clipboard on the Mac. I press the normal paste shortcut there. I never opened Chippy.

**History.** I press the global shortcut. The panel opens with the newest clip selected. I press `Enter`, or `1` to `6`. The panel closes and the clip is pasted into the app I was using.

**Pairing.** I choose "Add a laptop" on one machine and it shows a 7-character code that mixes letters and digits. I open Chippy on the other machine, choose the first laptop from the nearby list and type the code. Both screens confirm. Target: under 60 seconds.

**Laptop offline.** I copy while the other laptop is asleep. When it wakes, the clip appears in its history. It becomes the current clipboard only under the rules in section 5.

---

## 3. UI and design

The UI is the main reason someone should choose Chippy. Give it as much care as the sync engine.

### Character
Quick, tactile, quietly playful. It should feel like a well-made part of the operating system with one memorable idea of its own.

**The idea:** every copied item is a *chip*. Each paired laptop gets a *flavour*, a colour that marks the chips that came from it. You can see where something was copied at a glance.

Avoid: purple or blue gradients, glowing borders, glass effects stacked on glass, oversized headings, emoji as icons, cards inside cards, a dashboard look, and mascots. The playfulness comes from the chips, flavours and motion, not from jokes in the text.

### Panel
- 360 px wide. Height fits the content, up to about 460 px.
- Opened from the icon: anchored to the menu bar icon on macOS and the tray icon on Windows.
- Opened by shortcut: centred on the display that has the active window, slightly above the middle.
- Closes on `Esc`, on a click outside, or after pasting.
- Must fit on screen for every taskbar position, display scale and multi-monitor layout.

```
+------------------------------------------+
|  Chippy                    * MacBook  =  |   header: peer status, menu
|                                          |
|  | Meet at the north gate, 6:30       1  |   selected chip
|  |   Windows laptop, just now            |
|                                          |
|  | github.com/tauri-apps/tauri        2  |   link: domain emphasised
|  |   This Mac, 2 min                     |
|                                          |
|  | const relay = await connect()      3  |   code: monospace
|  |   Windows laptop, 14 min              |
|                                          |
|  | ************                       4  |   likely secret: masked
|  |   This Mac, 20 min                    |
|                                          |
|  Enter paste    C copy    Del remove     |   footer: key hints
+------------------------------------------+
```

The bar at the left of each row is the laptop's flavour.

### Chip rows
- Two lines at most: preview, then source laptop and age.
- The preview is one line, with whitespace collapsed and the end truncated. Holding `Space` shows the full text in a scrollable preview.
- Detect plain text, link, code, hex colour and likely secret. Show colours with a small swatch.
- Never fetch favicons, titles or link previews. That would leak what the user copied.
- Mask likely secrets, such as API keys, tokens and private keys, until the user holds `Space`.
- Whole row is clickable, at least 44 px high. Hover, selected and pressed states must be clearly different.
- Do not truncate laptop names to fewer than 12 characters.

### Colour
Use design tokens as CSS variables. No raw colour values in components.

| Token | Light | Dark |
|---|---|---|
| `--surface` | `#F7F8F8` | `#1C1F21` |
| `--surface-selected` | `#E6EAEB` | `#2C3134` |
| `--text` | `#16191B` | `#F0F2F3` |
| `--text-muted` | `#596267` | `#A3ADB2` |
| `--line` | `#D9DEE0` | `#353B3F` |
| `--focus` | `#16191B` | `#F0F2F3` |

Flavours, assigned in order when a laptop is paired and changeable by the user:

| Flavour | Light | Dark |
|---|---|---|
| Sea Salt | `#1677A8` | `#55B4E3` |
| Paprika | `#C8432B` | `#F27C61` |
| Vinegar | `#4F7D1F` | `#9BCB62` |
| Mustard | `#A87400` | `#EDBB45` |

The flavours are the only strong colours in the app. Do not use them for buttons or decoration. Colour is never the only signal, so always show the laptop name as well.

These values are a starting point. Check contrast (WCAG AA) on the real surfaces and adjust them if needed.

### Native feel
- Fonts: the system UI font on each platform (SF Pro, Segoe UI Variable) and the system monospace font for code. Do not bundle a web font.
- Text sizes: 13 px preview, 11 px metadata, 13 px semibold for headings. Use tabular numbers for ages and codes.
- Use the platform's native background material when available (macOS vibrancy, Windows 11 Mica or Acrylic) with a solid fallback. Text must stay readable over any wallpaper.
- Follow the system theme live, including accent-independent high contrast settings.
- Corner radius: follow the OS for the window, 8 px for the selected row. Nothing else needs rounding.
- Spacing on a 4 px grid.
- Use one consistent icon set with one stroke weight. The tray icon is a simple chip shape: a template image on macOS, and light and dark variants on Windows.

### Motion
- Panel opens in 120 ms with a fade and 4 px of movement. It closes in 80 ms.
- **Signature moment:** when a clip arrives from another laptop while the panel is open, its chip slides in from the edge and the flavour bar fills from top to bottom, 220 ms in total. The rows below move down smoothly.
- When a clip arrives with the panel closed, the tray icon gives one short pulse. No notification and no sound.
- Everything can be interrupted by input. Never make the user wait for an animation.
- With reduced motion enabled, use simple fades and no movement.

### Keyboard
| Key | Action |
|---|---|
| Up / Down | Move selection |
| `Enter` | Paste the selected clip |
| `1` to `6` | Paste that clip |
| `C` | Copy without pasting |
| `Space` (hold) | Preview the full text |
| `Delete` / `Backspace` | Remove the clip, with a short undo |
| `P` | Pause or resume sync |
| `Esc` | Close |

Default global shortcut: `Ctrl+Option+V` on macOS and `Ctrl+Alt+V` on Windows. It must be changeable. If registration fails because another app uses it, say so and ask for another. `Ctrl+Alt` equals `AltGr` on some keyboard layouts, so make sure typing is not affected.

### Every state needs a design
- First launch, not paired
- Paired, no clips yet
- Connected, connecting, laptop offline, paused
- Clip too large to sync
- Clipboard or accessibility permission missing
- Network blocked by a firewall
- Update available

### Writing
Plain, short, sentence case. Say what happened and what to do next.

| Situation | Text |
|---|---|
| No clips | "Copy something on either laptop. It will show up here." |
| Offline | "MacBook is offline. New clips will wait for it." |
| Paused | "Sync is paused. Nothing you copy is being shared." |
| Wrong code | "That code didn't match. Check the other laptop and try again." |
| Too large | "This clip is too large to sync. It's still on this laptop." |

Never show raw error codes, peer IDs or words such as "peer", "node" or "relay" in the main UI.

### Settings
One small window, grouped as: Laptops (rename, flavour, remove), Shortcut, Privacy (excluded apps, clear history), General (start at login, theme), About (version, updates, diagnostics). If a setting is not needed, leave it out.

### Accessibility
Full keyboard use, visible focus, correct roles and labels for VoiceOver and Narrator, 200% text scaling without clipping, and AA contrast.

---

## 4. Architecture

- **App shell:** Tauri 2
- **Core:** Rust. It owns the clipboard, history, networking, pairing and settings.
- **UI:** React, TypeScript in strict mode, Vite, and plain CSS with tokens. Avoid component libraries. Add an animation library only if CSS is not enough.
- **Networking:** iroh, for encrypted peer-to-peer connections with relay fallback. Use its local discovery so pairing and sync work on a LAN without internet.
- **Keys:** stored in macOS Keychain and Windows Credential Manager.

If iroh proves unsuitable after checking its docs and running a small test, stop and give me the evidence and one alternative.

```
crates/
  chippy-core/      clip model, history, sync rules; no OS or network code
  chippy-clipboard/ clipboard trait, macOS and Windows implementations
  chippy-net/       connections, protocol, pairing
src-tauri/          app shell, tray, windows, shortcut, commands
src/                UI
docs/               SPEC, DECISIONS, PROTOCOL, TESTING
```

Keep the sync rules in `chippy-core` free of OS and network code so they can be tested quickly with a fake clock, fake clipboard and fake network.

The UI receives only previews and IDs. It asks the core for full text when it needs it.

### Panel and focus
Pasting into the previous app is easy to get wrong, so prototype it early.

- **macOS:** use a non-activating panel so the previous app keeps focus. Sending the paste keystroke needs Accessibility permission. Ask only when the user first pastes from the panel. Without permission, copy the clip and say "Copied. Press Cmd+V to paste."
- **Windows:** remember the previous foreground window, restore it, then send the keystroke. This will not work for apps running as administrator, so fall back to copying in the same way.
- Wait for the shortcut's modifier keys to be released before sending the paste keystroke.

---

## 5. Clipboard and sync rules

### Reading
- **Windows:** use clipboard change events. Retry briefly when another app has the clipboard locked.
- **macOS:** there is no change event, so check the pasteboard change count about every 250 ms. Read the content only when the count changes. Recent macOS versions can ask permission or block background clipboard reading. Check the current behaviour, detect a denied state and guide the user to the correct setting.

### Never record or sync
- **macOS:** content marked `org.nspasteboard.ConcealedType` or `org.nspasteboard.TransientType`
- **Windows:** content with `ExcludeClipboardContentFromMonitorProcessing`, or with `CanIncludeInClipboardHistory` set to 0
- Anything copied from an app on the user's exclusion list
- Anything copied while sync is paused

Some password managers do not mark their content. Include common ones in the default exclusion list, and state this limit honestly in the docs.

### Writing received clips
- Preserve text exactly, including Unicode, line endings and trailing spaces.
- Prevent received clips from being passed on to other clouds: on Windows set `CanUploadToCloudClipboard` to 0, and on macOS restrict the pasteboard content to the current machine.

### No echo loops
- Each clip has a unique ID, origin laptop ID and content hash.
- After writing a received clip, recognise the resulting clipboard change as our own and do not send it.
- Ignore a clip ID that has already been seen.
- Copying the same text again moves it to the top and does not create a duplicate.

### Which clip wins
- The newest copy wins. Do not trust the laptops' clocks to agree: send the clip's age, not only a timestamp.
- A received clip must never replace something the user copied locally more recently.
- While a laptop is offline, keep up to 6 clips for it, in memory only.
- On reconnect, add missed clips to history. Set the clipboard only if the newest one is under 2 minutes old and nothing newer was copied locally.

### Limits
- Text up to 1 MB. Larger clips stay local and show the "too large" message.
- History is 6 clips, kept **in memory only** and cleared on quit.

---

## 6. Security and privacy

- All traffic is end-to-end encrypted. A relay can carry data but cannot read it.
- Each laptop has a long-term key pair. After pairing, accept connections only from known keys.
- **Pairing:** use a password-authenticated key exchange (such as SPAKE2) from an established library, bound to both laptops' keys. Codes expire after 2 minutes, work once, and are cancelled after 3 wrong attempts. Never send the code or a plain hash of it.
- For laptops on different networks, pair with a longer one-time invitation the user can copy.
- Do not design custom cryptography.
- Removing a laptop takes effect immediately and closes its connection.
- Never write clipboard content, previews, hashes, codes or keys to logs, crash reports or error messages.
- No analytics or telemetry.
- Treat every received message as hostile: enforce size limits, validate it and never crash on bad input. Fuzz the message parser.
- Render clip text as text, never as HTML. Use a strict content security policy and the minimum Tauri permissions.

Document the protocol and threat model in `docs/PROTOCOL.md`. The pairing design needs an independent security review before public release.

---

## 7. Targets

Measure these on real laptops and record the results. They are goals, not claims to publish.

| Target | Goal |
|---|---|
| Copy to available on the other laptop, same Wi-Fi | under 500 ms |
| Shortcut to visible panel | under 100 ms |
| Reconnect after waking, network available | under 5 s |
| CPU when idle | under 0.5% |
| Memory when idle | under 120 MB |
| Installer size | under 20 MB |
| Copies that arrive in a 1,000-copy test | 100% |

---

## 8. Milestones

### M1: prove sync
A bare tray app. Pair by pasting a temporary connection ticket. Sync plain text both ways. Add a GitHub Actions workflow that builds macOS (Apple Silicon and Intel) and Windows versions.

**Done when:** text syncs both ways between my two laptops, including after sleep, a Wi-Fi change, no internet on a shared LAN, and different networks. No echo loops in the 1,000-copy test.

### M2: make it safe
All rules in sections 5 and 6 except the final pairing flow: exclusions, offline clips, conflict rules, limits, pause, key storage.

**Done when:** every rule has an automated test, and I have confirmed on both laptops that password manager copies are not recorded.

### M3: the panel
The full section 3 panel, with every state, keyboard control, paste into the previous app and both themes. Before connecting real data, build a development-only gallery page showing every state in light and dark, take screenshots, compare them critically with section 3 and fix what looks weak.

**Done when:** I can use it for a full day without touching the mouse, and it looks right at 100%, 150% and 200% scaling.

### M4: pairing and first launch
Code pairing, nearby laptops, invitations, permission guidance and settings.

**Done when:** someone who has never seen Chippy can pair two laptops in under 60 seconds without help.

**Decision point:** I use Chippy daily for a week and compare it with CrossPaste. We continue only if Chippy is clearly better.

### M5: ready for others
Our own relay setup instead of public development relays, signed and notarised installers, signed auto-updates, diagnostics that contain no clipboard content, README and privacy page.

**Done when:** a clean Mac and a clean Windows machine can install, pair and update without security warnings caused by missing signatures.

---

## 9. Rules that always apply

- Clipboard content never appears in logs, tests with real data, analytics or crash reports.
- No feature outside section 1 without asking me.
- No new dependency without a reason in `docs/DECISIONS.md`.
- No `unwrap()` or `expect()` on input, network or OS results.
- Every bug fix comes with a test that would have caught it, where possible.
- Before each commit, run formatting, `clippy` with warnings as errors, type checking, and Rust and UI tests.
- Do not add a licence, publish a release or buy or configure a paid service without asking me.

### Manual test list, kept in `docs/TESTING.md`
Sleep and wake, Wi-Fi switch, VPN on and off, firewall on, one laptop offline, both laptops copying at the same moment, rapid repeated copies, 1 MB text, emoji, Hindi and Bengali text, right-to-left text, code with tabs, multiple monitors, full-screen apps, password managers, app restart, clock set wrong on one laptop.

---

## 10. Start here

1. Inspect the repo and follow section 0.
2. Check the current docs for Tauri 2, iroh, and clipboard access on macOS and Windows.
3. Give me a short M1 plan with the versions you chose, the main risks, and anything in this brief you disagree with.
4. Then build M1 without waiting, and stop when it is ready for me to test on both laptops.
