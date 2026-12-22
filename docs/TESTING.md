# Testing

`npm run check` covers the UI and `npm run check:core` covers the Rust code. One test needs a network that allows mDNS, so it is run by hand:

```
cargo test -p chippy-net --lib -- --ignored
```

## Checked so far

On one Windows 11 laptop:

- 1,000 copies in both directions through a real Windows clipboard and a real local connection: all arrived, no echoes
- Two nodes on the real network setup: pairing, sync, and a restart knowing only the other's key
- A process frozen for 25 seconds, as a stand-in for sleep: caught up in under 0.1 s after it resumed
- Laptops finding each other with no relay or address service
- The release app idle for a minute: 0.3% of one core, 40 MB. Installer 6 MB

These all ran on one machine. Sync between two laptops has not been tested.

UI with a mock core, in Chromium on Windows: every gallery state in light or dark, 200% text, keyboard control, and the arrival animation's timing.

## M1 on two laptops

- [ ] Pair, then copy text both ways
- [ ] Sleep each laptop for a minute, wake it, copy
- [ ] Move one laptop to another Wi-Fi network and back
- [ ] Router with its internet unplugged
- [ ] Different networks, such as one laptop on a phone hotspot
- [ ] Copy from a password manager: it must not arrive

## Needs testing on Windows

- The tray menu, its messages and the installer
- Real sleep, Wi-Fi changes and the firewall question
- The panel in a real window: position, focus, Mica or Acrylic behind it, 100%, 150% and 200% display scaling
- High contrast themes, Narrator, and the system text size setting
- `Ctrl+Alt+V` on layouts where that is AltGr

## Needs testing on macOS

- Everything. Nothing has run on a Mac yet. The clipboard code has only been type checked.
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
