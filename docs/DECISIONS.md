# Decisions

Newest first. Each entry says what was chosen and why.

## 2026-12-22: Shorter invitations and a demo laptop

- **Invitations are 83 characters instead of about 270.** They listed every address of the laptop. Now they hold only its ID and the secret, and the address is looked up, which every reconnection needs anyway. So whoever sees one no longer learns the laptop's IP addresses.
- **They cannot be 7 characters yet.** A short code only works if someone can count the wrong tries. On one network the other laptop does that. Between networks, a server has to match up the two laptops first. That could come with Chippy's own relay in M5.
- **The secret is 128 bits**, down from 256. It lasts 10 minutes and can only be tried against the running laptop, so it cannot be guessed.
- **`npm run demo` is a second laptop for people who have one.** It is an example in `chippy-net`, so it never ships. It uses the real network code, but its clipboard is a text box. The page is only served to this computer and refuses requests from other websites, because it shows what is copied.

## 2026-12-22: Code pairing before M2

The owner asked for codes in the app now, ahead of their place in M4. Still M4: the first launch screen, permission guidance and settings.

- **`spake2` 0.4 from RustCrypto checks the code**, as the brief suggests. It is the most used library for this, and nothing is reported against it. It has not been audited, so it belongs in the security review before a public release. `pake-cpace` is maintained but used far less, and `opaque-ke` is made for logging in to servers.
- **Its curve library is an older version (4.1.3) than the one iroh uses.** RUSTSEC-2026-0620 covers that version, but only the AVX-512 code in builds with nightly Rust. Chippy is built with stable.
- **`hkdf` and `sha2` make the two proofs.** `spake2` leaves that step to the app. iroh already brings both.
- **Proofs differ by side**, so a laptop cannot pass by repeating the one it was sent.
- **A laptop's name is announced only while its code is showing.** Announcing it all the time would tell every café network whose laptop it is. So "Add a laptop" has to be open on both laptops, and the window says so.
- **Closing the window ends the code.** An invitation keeps working for its 10 minutes, because people close the window to go and send it.
- **The window comes back when someone uses an invitation**, without taking the focus. That laptop now gets everything copied here, so whoever is here should see it.
- **A small window of its own, for now.** The panel is M3. The screens are the same ones, so they move into it later. Until flavours exist in the app, the last screen leaves them out.
- **The window can call six commands and nothing else.** They are listed in `build.rs` and `capabilities/pairing.json`. It loads nothing from the internet.
- **The window is closed, not hidden, when done.** It costs over 100 MB while open and nothing after.
- **`@tauri-apps/api`** is Tauri's own package for calling the Rust side.
- **Starting Chippy again opens the window if nothing is paired.** Windows 11 hides new tray icons, so people will look for it in the Start menu.

## 2026-12-22: Pairing codes are 7 letters and digits

The owner changed this from 6 digits, and the brief is updated to match. It raises the number of possible codes from one million to about 24 billion.

- **0, 1, I, L and O are never used**, because they are easy to mistake for each other. Capitals and spaces do not matter when typing.
- **Every code has at least one letter and one digit.**
- **It is shown in two groups**, such as `K7M 4QXP`. With large text it stops growing at 36 px, where seven wide letters fill the panel.
- The other rules stay: a code lasts 2 minutes, works once and is cancelled after 3 wrong tries. It still needs a password-authenticated key exchange, because 24 billion is few enough to try by computer.

## 2026-12-22: M1

- **Both laptops dial, and the one with the lower ID closes any spare connection.** Whichever wakes first reconnects, with no server to coordinate.
- **Each clip is acknowledged.** Clips without an acknowledgement are sent again after a reconnect, newest first, so the clipboard is written once.
- **Copies within 100 ms are ordered by cause, not age.** Each clip carries a counter that is higher than any its laptop had seen. A test showed that a quick reply could otherwise lose to the clip it replied to.
- **A received clip is dropped if something was copied here after it was chosen**, checked while Chippy holds the clipboard. This closes a gap of a few milliseconds.
- **No content hash**, although the brief lists one. Chippy compares the text itself, which is exact, and there is no hash to leak.
- **Discovery restarts when the network changes.** The mDNS library stays on the network it started on.
- **Router port mapping is off.** iroh asks the router to open a port by default. Hole punching and relays do the job without that.
- **Tickets are never synced** and are kept out of clipboard histories. They hold a random 128-bit secret, work once and last 10 minutes.
- **A fourth crate, `chippy-sync`.** It joins clipboard and network. Kept out of `src-tauri` so it can be tested without Tauri.
- **A log file** in the app's log folder, replaced on each start, to help with testing on two laptops. It has event names and delays only.

## 2026-12-22: Rust dependencies

| Crate                                        | Why                                                                                                       |
| -------------------------------------------- | --------------------------------------------------------------------------------------------------------- |
| tauri, tauri-build                           | App shell, from the brief                                                                                 |
| tauri-plugin-single-instance                 | Two copies would fight over the clipboard                                                                 |
| tauri-plugin-dialog                          | Answers after a menu click. Goes when the panel arrives in M4                                             |
| iroh, iroh-mdns-address-lookup, iroh-tickets | Connections, local discovery and ticket encoding                                                          |
| keyring                                      | Keychain and Credential Manager                                                                           |
| tokio, n0-future                             | iroh runs on them                                                                                         |
| windows-sys, objc2 and its framework crates  | Direct clipboard access. The general clipboard crates cannot set or read the privacy markers Chippy needs |
| libc                                         | A clock that counts through sleep on macOS                                                                |
| rand, subtle                                 | Ticket secret, and comparing it in constant time                                                          |
| serde, serde_json                            | The list of paired laptops, and tickets                                                                   |
| thiserror, tracing, tracing-subscriber       | Errors and the log                                                                                        |
| proptest (tests only)                        | Random scenarios and hostile input                                                                        |

## 2026-12-22: UI before M1

The brief starts with sync (M1). The owner asked to start with the UI, so the panel, pairing screens and settings were built first against a mock core. `Core` in `src/core/types.ts` is the contract M1 implements. The main risk is unchanged and still untested: clipboard access, pasting into the previous app, and the network.

## 2026-12-22: Differences from the brief

- **Space is in the footer hints.** Holding Space is the only way to read a full clip or a masked secret, so it needs to be discoverable. Hints are also buttons, which gives mouse users copy, read and remove.
- **Code is 12 px, not 13 px.** Monospace fonts run large. At 12 px code looks the same size as the text around it.
- **The pairing code is 28 px.** It is read from across a desk. Nothing else is larger than 13 px.
- **Controls use the row's 8 px radius.** Buttons look like the selected chip, so the app has one shape. Menu items use 4 px because they sit inside an 8 px menu.
- **Extra tokens:** `--surface-hover` and `--surface-pressed`, so hover, selected and pressed are clearly different. All values from the brief are unchanged and pass AA.

## 2026-12-22: Interaction choices

- **The selection follows its clip.** When a clip arrives while the panel is open, Enter still pastes what was selected. The numbers do shift, because 1 is always the newest.
- **One notice at a time**, in order of what stops Chippy working: clipboard, firewall, too large, paused, offline, update.
- **Copying with C keeps the panel open** and says "Copied." Pasting closes it.
- **Shortcuts read the physical key** for digits, and for letters on layouts that are not Latin, so Hindi, Bengali and AZERTY layouts work.
- **Both pairing roles are on one screen.** "Add a laptop" shows a code and lists nearby laptops, so nobody has to work out which laptop goes first.
- **A preview shows the first 20,000 characters.** A 1 MB clip opens at once, and the header says how much is shown.
- **The mark is a chip**, the panel's row drawn small. A crisp was tried and looked like a coffee bean at 16 px.

## 2026-12-22: UI dependencies

Runtime: React and React DOM only, as the brief asks. No component, icon, state or animation library. CSS and the Web Animations API cover all motion.

Versions are pinned exactly. Three are not the latest, because of the tools around them:

| Package    | Version | Why not newer                                 |
| ---------- | ------- | --------------------------------------------- |
| typescript | 6.0.3   | typescript-eslint supports versions below 6.1 |
| vitest     | 4.1.12  | Version 5 does not support Node 25            |
| jsdom      | 27.4.0  | Version 31 does not support Node 25           |

Development only: Vite and its React plugin (build), Vitest, jsdom and Testing Library (tests), ESLint with typescript-eslint and react-hooks (type-aware rules, and a ban on `dangerouslySetInnerHTML`), Prettier (formatting).
