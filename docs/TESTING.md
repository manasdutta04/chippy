# Testing

`npm run check` covers the UI and `npm run check:core` covers the Rust code. Two tests need a network that allows mDNS, so they are run by hand:

```
cargo test -p chippy-net --lib -- --ignored
```

## With one laptop

`npm run demo` starts a demo laptop at http://localhost:5188, with a code, invitations and a clipboard of its own. Pair it with the installed app, or with `npm run tauri dev`. "Go offline" shows what happens to copies it misses. Unpair it in Chippy's tray menu afterwards, because each start is a new laptop.

It cannot show what two real machines would: another operating system, sleep, or changing networks.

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

On GitHub's Apple silicon Mac: the sync rules and networking tests pass. The clipboard has no test there, and the Intel build is only compiled.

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

## Needs testing on Windows

- The tray icon and menu by hand. The test above sent them messages instead of clicking
- Installing while Chippy is running, and uninstalling
- "Add a laptop" in the light theme, and at display scaling other than 125%
- Real sleep, Wi-Fi changes and the firewall question
- The panel in a real window: position, focus, Mica or Acrylic behind it, 100%, 150% and 200% display scaling
- High contrast themes, Narrator, and the system text size setting
- `Ctrl+Alt+V` on layouts where that is AltGr

## Needs testing on macOS

- The app. It has never been opened on a Mac, and the clipboard code has only been compiled.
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
