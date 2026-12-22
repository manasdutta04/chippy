# Protocol

Version 1. What laptops say to each other, and what that protects against.

## Connections

Laptops connect with iroh: QUIC with TLS 1.3, where each side proves it holds the key it is known by. A laptop's ID is its public key. The private key is made on first use and kept in the macOS Keychain or Windows Credential Manager.

They find each other through mDNS on the local network, and through the address service run by the iroh team elsewhere. If no direct path works, a relay passes on encrypted packets.

| Protocol name   | Used for                                            |
| --------------- | --------------------------------------------------- |
| `chippy/pair/1` | Pairing. Refused unless a ticket has been given out |
| `chippy/sync/1` | Clips. Refused unless the other laptop is paired    |

Each uses one two-way stream, opened by the laptop that connected.

## Messages

Every message is a type (1 byte), a length (4 bytes) and that many bytes. Numbers are big-endian. Unknown types are skipped. A message that is too long or malformed ends the connection.

| Type | Name   | Content                                                                |
| ---- | ------ | ---------------------------------------------------------------------- |
| 1    | Hello  | version (2), laptop name                                               |
| 2    | Clip   | session (8), number (8), age in ms (8), order (8), format (1), content |
| 3    | Ack    | session (8), number (8)                                                |
| 4    | Pair   | ticket secret (32), laptop name                                        |
| 5    | Paired | laptop name                                                            |

- Names are UTF-8, at most 256 bytes. Control and text direction characters are removed.
- Clip format 0 is UTF-8 text, at most 1 MB. Clips in an unknown format are acknowledged and ignored.
- Session is random for each run of the app. With number, it identifies a clip.
- The receiver subtracts the age and half the round trip from its own clock to get the time of the copy. The laptops' clocks are never compared.
- Order is one more than the highest the sender had seen. It decides between copies less than 100 ms apart. If it is equal, the higher laptop ID wins.

## Pairing in M1

A ticket holds a laptop's ID, its addresses and a random 32-byte secret. The other laptop connects to exactly that ID and sends the secret, which works once and for 10 minutes. Short codes need a password-authenticated key exchange and come with M4.

## Threats

| Who                                      | What they can do                                                                                                                |
| ---------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------- |
| Someone on the same network              | See that Chippy is running, and this laptop's ID and addresses. Cannot read clips or connect                                    |
| Relay or address service                 | See laptop IDs, network addresses, and when and how much is sent. Cannot read clips                                             |
| Someone who gets an unused ticket        | Pair as a laptop. Tickets have to be sent privately                                                                             |
| A paired laptop that has been taken over | Read every new clip and write to the clipboard until it is removed. Cannot crash Chippy or exhaust its memory with bad messages |
| Someone using this laptop's account      | Read the clipboard and the key. Chippy does not protect against this                                                            |

Some password managers do not mark what they copy. Until there is a list of excluded apps (M2), Chippy syncs those passwords.

This design needs an independent security review before a public release.
