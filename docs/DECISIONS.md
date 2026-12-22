# Decisions

Newest first. Each entry says what was chosen and why.

## 2026-12-22: M4, pairing and first launch

First launch:

- **The first time Chippy starts, "Add a laptop" opens by itself.** "The first time" means that no laptop has ever been paired on this computer. Windows 11 hides the icon of a new app, so otherwise there would be nothing to see.
- **Adding a laptop stays in a window of its own**, which was open since M3. The panel closes when the keyboard goes elsewhere, and pairing must survive a look at the other laptop or a switch to another app for an invitation. The screens for pairing inside the panel are gone.
- **After 10 seconds without finding a laptop, the window says what may be in the way**: both laptops need the window open and the same Wi-Fi, and a firewall or, on a Mac, the permission for the local network. A button opens the right page of the system's settings. Invitations work without any of that, and their link is right below.
- **The window that confirms the pairing says how to open Chippy**, with the shortcut if it works and the icon if not.
- **Chippy sets itself to start at login when the first laptop is paired**, and that window says so. It only syncs while it runs, and someone who pairs a laptop means to use it. It does this once. After that the setting is the user's.

Settings:

- **Updates and diagnostics are left out of the settings.** Both are M5. The screens for them exist and appear when the app can do them.
- **This laptop's name is what the other laptops are told. A name given to another laptop stays on this one.** One is how a laptop introduces itself, the other is a nickname. Renaming this laptop makes it connect again, because laptops say their name when they connect.
- **A colour chosen in settings is this laptop's own view.** Nothing is sent, so the other laptop keeps showing the colours it had. Sending them would be a change to the protocol, and can come when someone misses it.
- **An app to ignore is chosen from the apps that are open**, not from a file dialog. It can then be added before anything was copied from it, it is named the way the rules will see it, and it works the same on both systems. Store apps on Windows are missing from the list, because their windows belong to one shared program.
- **The password managers that are ignored from the start are named in one sentence**, not listed one by one. One that the user chose to record after all gets a line with "Ignore again".
- **The tray menu loses "Unpair" and gains "Settings".** It keeps "Ignore copies from …", which is the quickest way after a copy went somewhere it should not have.
- **Clearing the history also stops clips that were still waiting for a laptop that is offline.** As with removing one clip.
- **The theme is given to the system, not to the pages.** Tauri tells each window and its web view which theme to use, and the pages follow as if the system had changed.
- **A shortcut is refused if it types a character**, as the usual one is checked at start. The old one stays until a new one works.
- **One settings file.** It began as the rules of M2 and now holds the shortcut, theme, names and one flag as well. The rules stay at the top of the file, so the file from M2 still reads.
- **The shapes that the windows get are files that both sides test against**: `src-tauri/shapes/`. The Rust tests compare what they send with the file, and the UI's tests draw each window from it. Before, each side had its own idea, and the settings window crashed on a field that only one of them knew.

Not done:

- **Noticing a firewall by itself.** Windows can be asked which rules exist for an app, which needs its COM interface. For now only the window for adding a laptop gives the hint, when it matters.
- **Permission guidance on a Mac** is words and a button that opens Privacy & Security. Nobody has seen either on a Mac.

Dependencies:

- **`tauri-plugin-autostart`** is Tauri's own plugin for starting at login. On Windows it writes one value in the user's part of the registry. On a Mac it makes a launch agent, which cannot be tried here.

## 2026-12-22: M3, the panel

The window:

- **The panel's window is made when Chippy starts and kept hidden.** Making one takes half a second, and the brief asks for 100 ms. While hidden the page is already drawn and kept up to date, so opening is only moving and showing a window. The cost is memory, see `TESTING.md`. Closing the window instead would give back about 100 MB and make every opening slow. The brief puts speed first.
- **A hidden panel tells Windows it may take its memory back**, and asks for it again before it shows. That does not make opening slower. Chippy is still about 190 MB with the panel ready, which is over the goal of 120 MB. The other choice is to close the window after a while without use, and open slowly the next time.
- **A click on the icon opens the panel. The menu is on the other mouse button**, as with most tray icons. The menu keeps what the panel does not have yet: unpairing, and ignoring an app.
- **The page says how tall the panel is, and the app sizes the window.** The app says how tall it may be, because a small display at a high scale cannot hold 460 px.
- **From the icon it grows away from the taskbar, from the shortcut it grows downwards**, so the edge nearest to where the eye was does not move.
- **A click on the icon while the panel is open closes it.** Windows takes the keyboard away on the way to the icon, which closes the panel first, so that click is not allowed to open it again.
- **Starting Chippy again opens the panel.** Before, it opened "Add a laptop" or a message.
- **The panel is solid, without the system's material behind it.** The brief asks for the material where there is one. It was tried on Windows 11: with a tenth of it showing through, the panel came out lighter than its own selected row, and how Windows mixes the two could not be worked out well enough to promise readable text over any wallpaper. Doing it properly means drawing the selected and hovered rows as tints instead of fixed colours, and measuring over light and dark wallpapers in both themes. On a Mac it also needs a private API.
- **Code is set in Consolas on Windows.** Cascadia Mono came first before, and looked bold next to the other rows in the dark theme.

Pasting:

- **Chippy notes which app is in front**, to know where to paste after a click on its icon. It keeps one window handle, in memory. The taskbar and what opens from it do not count as an app. From the desktop there is nothing to paste into.
- **If it cannot paste, it copies and says which keys to press.** That covers apps that run as administrator, a missing app to go back to, and keys held down for more than a second and a half.
- **Choosing a clip counts as copying it here.** It becomes the newest clip on every laptop, and its colour becomes this laptop's. The same happens when the same text is copied again in any app.
- **On a Mac the panel only copies.** It opens as an ordinary window. The brief asks for a window that leaves the other app in front, and for pressing Cmd+V with the Accessibility permission. Both need code that cannot be tried without a Mac, and a mistake there would stop Chippy from starting. This is not built, and is listed in `TESTING.md`.

The list:

- **The same text copied again is the same row.** It moves to the top and keeps the selection, with no flash of a row leaving and another arriving.
- **Removing a clip takes it out of this laptop's list.** It also stops it from going to a laptop that has not received it yet. It stays on the clipboard, and on a laptop that already has it. Undo works for 10 seconds. After that the text is forgotten.
- **Unpairing a laptop removes its clips from the list.** Nothing would say any more whose they were.
- **What kind of thing a clip is, is a guess** made from its first 4,000 characters, in `chippy-core`. A wrong guess changes how a row looks and nothing else. Likely secrets are: the way well-known keys and tokens begin, a private key, a line such as `password=…`, a link with a password in it, and one word that looks generated. A hash, a file name or an email address is not hidden.
- **A copy that is too large has no row.** Chippy never reads it, so there is nothing to show but the message.
- **"Connecting" lasts 10 seconds**, then the panel says the laptop is offline.

Flavours:

- **Each laptop chooses the colours itself, and two laptops still agree.** When a laptop pairs for the first time, the one with the lower ID is Sea Salt and the other Paprika, on both screens. Further laptops get the next free colour. Nothing is sent, so with three or more laptops they can disagree. M4 lets people change a flavour, and can send it then.
- **The icon is filled in for 0.6 seconds when a clip arrives.** A colour there would be a flavour without its laptop's name next to it.

The shortcut:

- **`tauri-plugin-global-shortcut`** is Tauri's own plugin, and the only new dependency. It registers the keys on both systems. Windows needs one call for that, and macOS an old API that cannot be tried here.
- **Chippy does not take Ctrl+Alt+V if that types a character.** On many layouts the right Alt key means Ctrl+Alt. Chippy asks every installed layout first. If one of them has a character there, or another app has the keys, the panel says so.
- **The shortcut cannot be changed yet.** That is in the settings window, which is M4.

Also:

- **Adding a laptop keeps its own window for now.** The panel closes when it loses the keyboard, which is wrong for copying an invitation from another app. M4 decides where it goes. The window now shows the two colours.
- **`webview2-com` and `windows-core` are named as dependencies.** Tauri already brings both. Chippy needs them to tell the web view to rest.
- **Digits also work without a physical key code.** Remote desktops and on-screen keyboards do not always send one.
- **A new copy is left alone for 50 ms before Chippy reads it, on Windows.** Many programs, among them everything written in .NET, copy in two steps. Chippy used to read between the two, and the program then said that copying had failed. The test script for this milestone lost a clipboard that way. macOS only looks every 250 ms.

## 2026-12-22: M2

- **Ignored apps are checked before the text is read**, so what is ignored never enters Chippy's memory.
- **One ignored app is enough.** Chippy looks at the app that filled the clipboard and at the one in front. If they differ it may skip an ordinary copy, which is better than sending a password.
- **Browsers are not ignored**, although password managers run in them. That would stop most copies. The limit is described in `PROTOCOL.md`.
- **The built-in list is separate from the user's choices.** A password manager added in a later version is ignored for everyone, except where someone chose otherwise.
- **The names in that list come from Homebrew's and Scoop's package lists.** 1Password's and RoboForm's Windows names come from other public listings. Dashlane, Keeper on Windows and Apple's two apps are unconfirmed, and marked in the code.
- **The tray menu can ignore the app last copied from**, and undo it. That makes the rule usable before the settings window is connected in M4. The name of that app is kept in memory only and never logged.
- **Pausing disconnects.** The other laptop then keeps clips as it does for a laptop that is off, so nothing new was needed in the protocol, and nothing can arrive by accident.
- **Copies made while paused are never sent later.** Before the rules change, Chippy deals with every waiting copy under the old ones.
- **Pause survives a restart.** Someone who paused Chippy would not expect a reboot to undo it.
- **If the settings file is damaged, Chippy starts paused and says so.** It may have listed apps to ignore.
- **The tray menu is not replaced while it is open.** On Windows, replacing it made the next click do nothing, so "Pause sync" could fail without a word. Chippy now waits until the menu has closed. macOS has not been checked for this.
- **Mac clipboard tests use a private pasteboard**, so they can run on GitHub's Mac and never touch the clipboard of the person running them.
- **No new dependencies.** `chippy-core` now uses `serde`, so that the rules can be saved, and the app uses `windows-sys` to ask Windows whether its menu is open.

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
| serde, serde_json                            | Paired laptops, settings, and tickets                                                                     |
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
