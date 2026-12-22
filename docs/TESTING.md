# Testing

`npm run check` covers the UI and `npm run check:core` covers the Rust code. Two tests need a network that allows mDNS, so they are run by hand:

```
cargo test -p chippy-net --lib -- --ignored
```

## With one laptop

`npm run demo` starts a demo laptop at http://localhost:5188, with a code, invitations and a clipboard of its own. Pair it with the installed app, or with `npm run tauri dev`. "Go offline" shows what happens to copies it misses. Unpair it in Chippy's tray menu afterwards, because each start is a new laptop.

It cannot show what two real machines would: another operating system, sleep, or changing networks.

## Every rule and its test

Sections 5 and 6 of the brief. "Mac" means the test runs on GitHub's Mac, with a pasteboard of its own.

| Rule                                                    | Tested in                                                                     |
| ------------------------------------------------------- | ----------------------------------------------------------------------------- |
| Retry while another app has the clipboard               | `chippy-clipboard/tests/windows.rs`                                           |
| Content marked as private                               | The same, each marker on its own. Mac: `macos.rs`                             |
| Ignored apps, password managers from the start          | The same two, and `chippy-core/src/rules.rs`                                  |
| Pause: nothing recorded, sent or received, or sent late | The same two, `chippy-net/tests/sync.rs` and `chippy-sync/tests/windows.rs`   |
| Text is kept exactly                                    | `chippy-clipboard` on both systems, `chippy-core/tests/rules.rs`              |
| Received clips stay out of Windows' cloud clipboard     | `chippy-clipboard/tests/windows.rs`                                           |
| No echoes, no clip handled twice, no duplicates         | `chippy-core/tests/rules.rs`, and 1,000 copies in `chippy-sync`               |
| The newest copy wins, with clocks that disagree         | `chippy-core/tests/rules.rs`                                                  |
| A received clip never replaces a newer local copy       | The same, and `chippy-clipboard` on both systems                              |
| Missed clips: 6 at most, one write, 2 minutes           | `chippy-core/tests/rules.rs`                                                  |
| 1 MB limit and the message                              | `chippy-clipboard` on both systems, `src-tauri/src/tray.rs`                   |
| The key is kept in the keychain and never replaced      | `src-tauri/src/store.rs`, with the real keychain                              |
| Only paired laptops connect, and removing one cuts it   | `chippy-net/tests/sync.rs`                                                    |
| Codes and invitations                                   | `chippy-net/tests/sync.rs` and `chippy-net/src/code.rs`                       |
| Nothing private in the log                              | `chippy-net/tests/log.rs`                                                     |
| Hostile messages                                        | `chippy-net/src/wire.rs` with random and damaged messages, `tests/sync.rs`    |
| Clips drawn as text, strict policy, few permissions     | `src/panel/Panel.test.tsx`, `src/window-permissions.test.ts`, and a lint rule |

Without a test of its own:

- On macOS, keeping received clips on the current machine. The system offers no way to check it.
- On macOS, noticing that clipboard access was refused. GitHub's Mac cannot be asked for permission.
- History is in memory only and there is no telemetry: there is no code that would do either.
- Encryption, which is iroh's.

To try the message parser with far more input than usual:

```
PROPTEST_CASES=3000000 cargo test --release -p chippy-net --lib -- no_harm
```

## Checked so far

On one Windows 11 laptop:

- 1,000 copies in both directions through a real Windows clipboard and a real local connection: all arrived, no echoes
- Two nodes on the real network setup: pairing, sync, and a restart knowing only the other's key
- A process frozen for 25 seconds, as a stand-in for sleep: caught up in under 0.1 s after it resumed
- Laptops finding each other with no relay or address service
- The release app idle for a minute: 0.3% of one core, 40 MB. Installer 6 MB
- The installed app, worked through its real tray menu, with a test program on the same laptop standing in for the other one: pairing, text both ways, 1 MB of text, private content held back, a clip missed while the other was offline, quit and restart, and unpairing
- "Add a laptop" in the installed app, with the same stand-in and real mDNS: showing a code and typing one, wrong codes, the third wrong try, a used code, an expired code, closing the window, copied and pasted invitations, a clip each way after pairing, unpairing, and starting Chippy twice. The window opens in about half a second and the other laptop's name appears in it in under 0.2 s
- The demo laptop with the installed app: its code, the app's code, both kinds of invitation, a clip each way, and a clip missed while offline
- Finding a laptop from a new invitation with local discovery off, as between networks: 5 of 5, in under 2 s
- Memory with that window open: 360 MB in 7 processes, 154 MB of it not shared. After it closes: 39 MB, as before
- Installing over an older version after quitting it

These all ran on one machine. Sync between two laptops has not been tested.

M2, with the installed app and a stand-in laptop:

- Pausing from the tray menu disconnects, nothing gets through either way, it is still paused after quitting and starting again, and resuming fetched the waiting clip in 0.6 s. The clip copied while paused never left
- An app ignored and allowed again from the tray menu
- Unmarked copies from a test program renamed to `KeePassXC.exe`, `1Password.exe` and `Bitwarden.exe` stayed here. **No real password manager has been tried yet**
- 1 MB + 12 bytes stayed here, with the message in the menu
- A damaged settings file: Chippy started paused and said so
- "Pause sync" and "Unpair" clicked in a menu that was open while something changed. Before the fix that click was lost
- Six million random or damaged messages through the parser

On GitHub's Apple silicon Mac: the tests for the sync rules, networking, clipboard and Keychain pass. The app itself is not opened there, and the Intel build is only compiled.

UI with a mock core, in Chromium on Windows: every gallery state in light or dark, 200% text, keyboard control, and the arrival animation's timing.

## M1 on two laptops

- [ ] Choose "Add a laptop" on both. Each should list the other
- [ ] Pair with a code, then copy text both ways
- [ ] Unpair, then pair again with an invitation
- [ ] Sleep each laptop for a minute, wake it, copy
- [ ] Move one laptop to another Wi-Fi network and back
- [ ] Router with its internet unplugged
- [ ] Different networks, such as one laptop on a phone hotspot
- [ ] Copy from a password manager: it must not arrive

## M2 on each laptop

With one laptop, use the demo laptop as the other.

- [ ] Copy a password from your password manager's app: it must not arrive
- [ ] The same from its browser extension. Not every extension marks its copies, so this one may arrive. If it does, note which one
- [ ] Copy something ordinary, open the tray menu, choose "Ignore copies from …", copy again: it must not arrive
- [ ] "Pause sync", copy, "Resume sync": that copy must not arrive, and the next one must

## Needs testing on Windows

- The tray icon and menu by hand. The test above sent them messages instead of clicking
- Installing while Chippy is running, and uninstalling
- "Add a laptop" in the light theme, and at display scaling other than 125%
- Real sleep, Wi-Fi changes and the firewall question
- The panel in a real window: position, focus, Mica or Acrylic behind it, 100%, 150% and 200% display scaling
- High contrast themes, Narrator, and the system text size setting
- `Ctrl+Alt+V` on layouts where that is AltGr

## Needs testing on macOS

- The app. It has never been opened on a Mac
- Which app a copy came from: password manager apps, and helpers in the menu bar
- Choosing something in the menu bar menu while a laptop connects or disconnects
- "Add a laptop": the window, its focus, and finding laptops nearby
- M1: clipboard permission, local network permission, Keychain prompts, polling while in the background, waking from sleep
- UI: WebKit, SF Pro, vibrancy and VoiceOver

## Manual test list

Run on both laptops once sync exists.

- [ ] Sleep and wake
- [ ] Wi-Fi switch
- [ ] VPN on and off
- [ ] Firewall on
- [ ] One laptop offline
- [ ] Both laptops copying at the same moment
- [ ] Rapid repeated copies
- [ ] 1 MB text
- [ ] Emoji
- [ ] Hindi and Bengali text
- [ ] Right-to-left text
- [ ] Code with tabs
- [ ] Multiple monitors
- [ ] Full-screen apps
- [ ] Password managers
- [ ] App restart
- [ ] Clock set wrong on one laptop
