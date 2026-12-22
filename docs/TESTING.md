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
| A copy made in two steps is left to finish              | The same                                                                      |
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

And for the panel, from section 3:

| Rule                                                        | Tested in                                                                  |
| ----------------------------------------------------------- | -------------------------------------------------------------------------- |
| Fits on screen for every taskbar position, scale and layout | `src-tauri/src/place.rs`                                                   |
| Every key, and the selection staying with its clip          | `src/panel/keys.test.ts`, `src/panel/Panel.test.tsx`                       |
| Text, link, code, colour and likely secret                  | `chippy-core/src/look.rs`                                                  |
| A secret is on screen only while Space is held              | `src/panel/Panel.test.tsx`, and `panel.rs` for what is sent                |
| Choosing a clip counts as copying it                        | `chippy-clipboard` on both systems, `chippy-sync`                          |
| Removing a clip, and undoing that                           | `chippy-core/tests/rules.rs`, `chippy-net/tests/sync.rs`                   |
| Colours for laptops                                         | `src-tauri/src/flavours.rs`                                                |
| AA contrast                                                 | `src/styles/tokens.test.ts`                                                |
| Each window can call only its own commands                  | `src/window-permissions.test.ts`                                           |
| The window opens, closes and reports its height             | `src/panel/PanelWindow.test.tsx`, `src/core/panel-bridge.test.ts`          |
| What each window is sent has the shape its screens read     | `src-tauri/shapes/`, used by the Rust tests and `src/core/shapes.test.tsx` |
| Names, nicknames, clearing the list                         | `chippy-net/tests/sync.rs`, `chippy-core/tests/rules.rs`                   |
| Which keys may be a shortcut, and the saved settings        | `src-tauri/src/shortcut.rs`, `src-tauri/src/prefs.rs`                      |
| Settings and pairing help on screen                         | `src/settings/Settings.test.tsx`, `src/pairing/PairingWindow.test.tsx`     |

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

M3, with a debug build of the app at 125% scaling, in the dark theme, on one display with the taskbar at the bottom:

- The panel opens from the icon, 12 px above the taskbar, 360 px wide and as tall as what it shows
- Ctrl+Alt+V opens it centred, 142 px down, with the newest clip selected and the keyboard in it. Showing it took 15 to 46 ms, and the first frame came 3 to 7 ms later. After 25 seconds of rest the same
- Ctrl+Alt+V again, or Esc, closes it and gives the keyboard back to the app that had it. It survives Alt+F4
- Real key presses: 2 pasted the second clip into another window, exactly, and so did Down and Enter. The pasted clip became the newest, with no duplicate
- Six copies, one of each kind and one in Hindi, were drawn as text, likely secret, colour, code and link. The made-up token was not in the page until Space was held
- C, Delete, Ctrl+Z, Space and P, sent to the hidden panel as key events instead of pressed, so as not to disturb the person using the laptop
- With the demo laptop: pairing, the two colours in the window, its copy in the panel 37 ms later with its name and colour, a chosen clip becoming the newest on both, "connecting" and then "offline" after 10 s, a clip removed while it was offline, and pause
- The installed release build went through the same, except the real key presses. It showed the panel in 21 to 32 ms, and the demo laptop's copy was in the panel after 10 ms
- Memory of that build with the panel ready and hidden: about 190 MB in use in 7 processes, 175 MB of it private. **The goal is 120 MB**, and before there was a panel it was 40 MB. The rest described in `DECISIONS.md` roughly halves what a debug build keeps in use, from 423 MB to 206 MB
- Not tried: "Enter" straight after the shortcut and a held Shift key. Those tests take the keyboard, and one of them collided with the laptop being used

M4, with a test build at 125% scaling and the demo laptop. Everything here was done through the pages of the app's own windows, without real key presses:

- With no laptop ever paired, "Add a laptop" opened by itself with a code
- After pairing, the window named both colours and the shortcut
- Settings: a new name for this laptop reached the demo laptop at once. A name given to the demo laptop showed in the panel and stayed here. Another colour showed in the panel. Light and dark changed both windows. Another shortcut was taken and shown, then the usual one again
- "Add an app" offered the apps that were open, by the names they give themselves. A copy from the chosen one was neither recorded nor sent, and after removing it again the next copy was
- "Clear" emptied the panel. Start at login went on and off, and the registry agreed. "Remove" unpaired the demo laptop and cut it off. Esc closed the window
- The tray menu has "Settings" and no longer "Unpair"
- The installed release build went through pairing and settings as well. There it set itself to start at login at the first pairing, said so in the window, and the registry agreed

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

## M4 on two laptops

The done-criterion is someone who has never seen Chippy pairing two laptops in under 60 seconds without help. That needs two laptops and a person, so it is not checked yet.

- [ ] Install Chippy on a laptop that never had it. "Add a laptop" should open by itself
- [ ] Do the same on the second laptop. Each should list the other within a few seconds
- [ ] Hand both to someone else with no explanation, and time it
- [ ] With one laptop on a phone hotspot: after 10 seconds the window should say what may be in the way, and an invitation should still work
- [ ] After pairing, restart both laptops: Chippy should be running again
- [ ] In settings on one laptop, rename it: the other should show the new name
- [ ] Settings, Privacy, "Add an app", with a password manager open: its copies must not arrive

## M3 on Windows

With one laptop, pair the demo laptop first so that there are two colours.

- [ ] Press Ctrl+Alt+V in a few apps: a browser, a text editor, a terminal, a chat app. Press Enter, or 1 to 6. The clip must land where the cursor was
- [ ] The same from an app that runs as administrator: Chippy should say "Copied. Press Ctrl+V to paste."
- [ ] Click the icon, also when it is among the hidden icons. Click it again to close
- [ ] Up, Down, C, Space held, Delete and then Ctrl+Z, P, Esc
- [ ] Copy on the demo laptop while the panel is open: the chip should slide in. With the panel closed: the icon is filled in for a moment
- [ ] Display scaling at 100%, 150% and 200%, in Settings, System, Display
- [ ] Light and dark, in Settings, Personalization, Colors
- [ ] A day without the mouse

## Needs testing on Windows

- The tray icon and menu by hand. The test above sent them messages instead of clicking
- Installing while Chippy is running, and uninstalling
- "Add a laptop" in the light theme, and at display scaling other than 125%
- Real sleep, Wi-Fi changes and the firewall question
- The panel at 100%, 150% and 200% display scaling, in the light theme, and with the taskbar anywhere but the bottom. The arithmetic for all of these is tested, the look is not
- A second display, also one with another scale
- The panel over a full-screen app
- Pasting into an app that runs as administrator
- The arrival animation and the icon's pulse, which have only been seen in the browser and in the code
- A keyboard layout where Ctrl+Alt+V types a character. Chippy should then leave the shortcut alone and say so
- High contrast themes and Narrator
- **Not built:** following the text size setting in Windows' accessibility settings. The panel can show text at 200%, and nothing tells it to yet
- **Not built:** noticing a firewall. The panel has the message, and nothing raises it yet
- "Open firewall settings" in the window for adding a laptop. The command comes from Microsoft's documentation and was not run, because it opens a window of the system
- Whether Windows asks about the firewall on a fresh laptop, and what happens after "Cancel"
- A new shortcut with real key presses. The test only checked that Windows accepted it

## Needs testing on macOS

- The app. It has never been opened on a Mac
- The panel: where it opens, whether it closes on a click outside, and Control+Option+V
- Start at login, which on a Mac makes a launch agent
- "Add an app", which on a Mac lists the apps in the Dock
- The button that opens Privacy & Security, and the page it lands on
- **Not built:** pasting into the app in use, and a panel that leaves that app in front. On a Mac the panel copies and says "Copied. Press Cmd+V to paste."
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
