# Protocol

Version 1. What laptops say to each other, and what that protects against.

## Connections

Laptops connect with iroh: QUIC with TLS 1.3, where each side proves it holds the key it is known by. A laptop's ID is its public key. The private key is made on first use and kept in the macOS Keychain or Windows Credential Manager.

They find each other through mDNS on the local network, and through the address service run by the iroh team elsewhere. If no direct path works, a relay passes on encrypted packets.

| Protocol name   | Used for                                                                   |
| --------------- | -------------------------------------------------------------------------- |
| `chippy/pair/1` | Pairing. Refused unless a code is showing or a ticket has been given out   |
| `chippy/sync/1` | Clips. Refused unless the other laptop is paired, and while sync is paused |

Each uses one two-way stream, opened by the laptop that connected.

## Messages

Every message is a type (1 byte), a length (4 bytes) and that many bytes. Numbers are big-endian. Unknown types are skipped. A message that is too long or malformed ends the connection.

| Type | Name     | Content                                                                |
| ---- | -------- | ---------------------------------------------------------------------- |
| 1    | Hello    | version (2), laptop name                                               |
| 2    | Clip     | session (8), number (8), age in ms (8), order (8), format (1), content |
| 3    | Ack      | session (8), number (8)                                                |
| 4    | Pair     | ticket secret (16), laptop name                                        |
| 5    | Paired   | laptop name                                                            |
| 6    | Exchange | one half of the code exchange (33)                                     |
| 7    | Confirm  | proof (32), laptop name                                                |

- Names are UTF-8, at most 256 bytes. Control and text direction characters are removed. A laptop that is given another name connects again, because Hello is the only place for a name. A name that the user gives to another laptop stays on their own.
- Clip format 0 is UTF-8 text, at most 1 MB. Clips in an unknown format are acknowledged and ignored.
- Session is random for each run of the app. With number, it identifies a clip.
- The receiver subtracts the age and half the round trip from its own clock to get the time of the copy. The laptops' clocks are never compared.
- Order is one more than the highest the sender had seen. It decides between copies less than 100 ms apart. If it is equal, the higher laptop ID wins.

## Copies that stay on the laptop

Chippy leaves a copy alone, without reading its text, if one of these is true:

- Sync is paused.
- It came from an ignored app. Common password managers are ignored from the start, and the tray menu can add or remove an app.
- The app marked it as private. On Windows that is `ExcludeClipboardContentFromMonitorProcessing`, or `CanIncludeInClipboardHistory` set to 0. On macOS it is `org.nspasteboard.ConcealedType` or `org.nspasteboard.TransientType`.

Text over 1 MB is not sent either. Any copy counts as the newest one, so an older clip never replaces it.

**Which app it came from.** Windows says which window filled the clipboard. Chippy checks that app and the one in front, and one ignored app is enough. macOS does not say, so Chippy checks the app in front now, the one in front a quarter of a second earlier, and `org.nspasteboard.source` if the content has it.

**While paused**, a laptop has no connections and accepts none, except to pair. To the others it looks switched off: they keep up to 6 clips for it and try again at least every 30 seconds. When it resumes it connects at once, and the usual rules decide what reaches the clipboard. What was copied on it while paused is never recorded or sent, even after it resumes.

### What this cannot catch

- **Password managers inside a browser.** Their copies look like any other copy from that browser. Unless the extension marks them, they are synced.
- **Apps that are not on the list and mark nothing.** The list is in `crates/chippy-core/src/rules.rs`. Its names come from package lists, not from trying each app.
- **On macOS, an app that copies without coming to the front**, such as a menu bar helper, if it neither marks the content nor names itself.

Pausing always works.

## The list of recent clips

Each laptop keeps its own list of the last 6 clips, in memory. Nothing in the protocol is about the list: it is made from the clips that were copied here and the clips that arrived.

- **Choosing a clip from the list** copies it on that laptop. It is sent as a new clip, like any other copy.
- **Removing a clip** takes it out of that laptop's list. If it was still waiting for a laptop that was offline, it is not sent to that laptop any more. A laptop that already has it keeps it, and it stays on the clipboard. There is no message that asks another laptop to forget a clip.
- **Unpairing a laptop** removes its clips from the list.
- **What the panel is given** is one line of each clip, and for a clip that looks like a password or key nothing at all. It asks for the full text of one clip while the user holds Space, and drops it afterwards.

## Pairing with a code

For laptops on the same network. One laptop shows 7 characters from `23456789ABCDEFGHJKMNPQRSTUVWXYZ`, at least one of them a letter and one a digit. That is about 24 billion codes. The code is typed on the other laptop and is never sent.

While a code is showing, that laptop adds its name to its mDNS announcement (the `user-data` attribute). The other laptop lists the names it hears. The name is announced at no other time, and never to the address service.

1. The laptop where the code was typed connects, and sends its half of a SPAKE2 exchange (Ed25519 group, side A).
2. The laptop that shows the code answers with its half (side B).
3. Both feed in the code and the two laptop IDs, the typing laptop's first, and each gets a key. The keys are equal only if all three match.
4. Each side's proof is HKDF-SHA256 of that key with no salt. The info is `chippy/pair/1 typed the code` or `chippy/pair/1 showed the code`.
5. The typing laptop sends its proof and name. If the proof is right, the other one adds it and answers with its own proof and name. The typing laptop checks that before it adds anything.

A code works once, for 2 minutes, and stops when its window closes. The third wrong proof ends it, whoever sent them. Tries are judged one at a time, so opening many connections at once does not help. A connection is closed with 1 when there is no such code or ticket, 3 for a wrong code and 4 when that was the last try.

TLS has already proved that each laptop holds the key for its ID. Because both IDs go into the exchange, someone in the middle would need the code as well.

The exchange is the `spake2` crate from RustCrypto. **It has not been audited**, and it follows an early draft of SPAKE2 rather than RFC 9382.

## Pairing with a ticket

For laptops on different networks. The app calls it an invitation. A ticket is `chippy` followed by a laptop's ID and a random 16-byte secret in base32, 83 characters in all. It holds no address. The other laptop looks the ID up, as it does for every later connection, connects to exactly that ID and sends the secret, which works once and for 10 minutes. Pairing in either way cancels any other code or ticket.

## Threats

| Who                                         | What they can do                                                                                                                                                                                              |
| ------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Someone on the same network                 | See that Chippy is running, and this laptop's ID and addresses. While a code is showing, also its name, and make up to 3 guesses at the code. Can end a code with wrong guesses. Cannot read clips or connect |
| Relay or address service                    | See laptop IDs, network addresses, and when and how much is sent. Cannot read clips                                                                                                                           |
| Someone who pretends to be the other laptop | Put any name in the nearby list. If the code is typed there, they get one guess at it and are not added                                                                                                       |
| Someone who gets an unused ticket           | Pair as a laptop. Tickets have to be sent privately                                                                                                                                                           |
| A paired laptop that has been taken over    | Read every new clip and write to the clipboard until it is removed. Cannot crash Chippy or exhaust its memory with bad messages                                                                               |
| Someone using this laptop's account         | Read the clipboard, the key and the list of ignored apps. Chippy does not protect against this                                                                                                                |

Some password managers do not mark what they copy. See [what this cannot catch](#what-this-cannot-catch).

This design needs an independent security review before a public release.
