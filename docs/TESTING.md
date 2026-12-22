# Testing

`npm run check` runs formatting, lint, types, tests and a production build.

## Checked so far

UI with a mock core, in Chromium on Windows: every gallery state in light or dark, 200% text, keyboard control, and the arrival animation's timing.

## Needs testing on Windows

- The panel in a real window: position, focus, Mica or Acrylic behind it, 100%, 150% and 200% display scaling
- High contrast themes, Narrator, and the system text size setting
- `Ctrl+Alt+V` on layouts where that is AltGr

## Needs testing on macOS

- Everything. Nothing has run on a Mac yet, including the UI in WebKit, SF Pro, vibrancy and VoiceOver.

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
