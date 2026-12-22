import type { ClipKind, ClipOrigin, ClipPreview, Laptop, Snapshot } from '../core/types';

/** Everything here is invented. Real clipboard content never goes into fixtures. */

const MINUTE = 60_000;

export const mac: Laptop = {
  id: 'mac',
  name: 'MacBook',
  flavour: 'paprika',
  connection: 'connected',
};

export interface MockClip extends ClipPreview {
  readonly text: string;
}

export type Scenario = Omit<Snapshot, 'clips' | 'hasClips'> & {
  readonly clips: readonly MockClip[];
  /** What the mock answers when the UI asks it to paste. */
  readonly pasteOutcome?: 'pasted' | 'copied' | 'copied-needs-permission';
};

const here: ClipOrigin = { name: 'This laptop', flavour: 'sea-salt', isThisLaptop: true };
const there: ClipOrigin = { name: 'MacBook', flavour: 'paprika', isThisLaptop: false };

let nextId = 0;

export function mockClip(
  kind: ClipKind,
  text: string,
  from: 'here' | 'there' | ClipOrigin,
  minutesAgo: number,
  extra: Partial<MockClip> = {},
): MockClip {
  const origin = from === 'here' ? here : from === 'there' ? there : from;
  return {
    id: `clip-${nextId++}`,
    kind,
    text,
    preview: kind === 'secret' ? null : text.replace(/\s+/g, ' ').trim().slice(0, 300),
    origin,
    copiedAt: Date.now() - minutesAgo * MINUTE,
    ...extra,
  };
}

const packingList = `Meet at the north gate, 6:30

Bring:
  - the blue tent (poles are in the other bag)
  - two head torches
  - stove, and the small pan

Train back is 17:42 from platform 3. If anyone is running late, message the group before we lose signal.`;

const relaySnippet = `const relay = await connect({
	host,
	timeout: 5_000,
});

for await (const clip of relay.clips()) {
	history.push(clip);
}`;

const everydayClips = [
  mockClip('text', packingList, 'there', 0),
  mockClip('link', 'https://github.com/tauri-apps/tauri', 'here', 2),
  mockClip('code', relaySnippet, 'there', 14),
  mockClip('secret', 'not-a-real-key-0000-0000-0000', 'here', 20),
  mockClip('colour', '#C8432B', 'there', 47),
  mockClip('text', 'Flat 4, 18 Harbour Street, second bell from the top', 'here', 130),
];

const base: Scenario = {
  platform: 'windows',
  version: '0.1.0',
  thisLaptop: { name: 'ThinkPad', flavour: 'sea-salt' },
  laptops: [mac],
  clips: everydayClips,
  paused: false,
  clipboardBlocked: false,
  firewallBlocked: false,
  showTooLarge: false,
  shortcut: { modifiers: ['ctrl', 'alt'], code: 'KeyV' },
  shortcutProblem: null,
  update: { status: 'idle' },
  pairing: { nearby: [], code: null, completed: null },
  opensWith: { modifiers: ['ctrl', 'alt'], code: 'KeyV' },
  startsAtLogin: true,
  settings: {
    startAtLogin: true,
    theme: 'system',
    excludedApps: [{ id: 'notes', name: 'Journal' }],
    passwordManagers: ['1Password', 'Bitwarden', 'Enpass', 'KeePassXC', 'Proton Pass'],
    recordedApps: [],
  },
};

const onMac: Scenario = {
  ...base,
  platform: 'macos',
  thisLaptop: { name: 'MacBook', flavour: 'paprika' },
  laptops: [
    { id: 'win', name: 'Windows laptop', flavour: 'sea-salt', connection: 'connected' },
  ],
  clips: everydayClips.map((clip) => ({
    ...clip,
    origin: clip.origin.isThisLaptop
      ? { name: 'Windows laptop', flavour: 'sea-salt', isThisLaptop: false }
      : { name: 'This Mac', flavour: 'paprika', isThisLaptop: true },
  })),
};

const unpaired: Scenario = { ...base, laptops: [], clips: [] };
const nearby = [
  { id: 'mac', name: 'MacBook' },
  { id: 'studio', name: 'Studio laptop' },
];

export const scenarios = {
  connected: base,
  connectedMac: onMac,
  connecting: { ...base, laptops: [{ ...mac, connection: 'connecting' }] },
  offline: { ...base, laptops: [{ ...mac, connection: 'offline' }] },
  paused: { ...base, paused: true },
  empty: { ...base, clips: [] },
  oneClip: { ...base, clips: everydayClips.slice(0, 1) },
  unpaired,
  unpairedNearby: { ...unpaired, pairing: { ...unpaired.pairing, nearby } },
  // Chippy never reads a copy that is too large, so it has no row.
  tooLarge: { ...base, showTooLarge: true },
  shortcutInUse: { ...base, shortcutProblem: 'in-use' },
  shortcutTypes: { ...base, shortcutProblem: 'types' },
  clipboardBlocked: { ...onMac, clipboardBlocked: true },
  firewall: {
    ...base,
    firewallBlocked: true,
    laptops: [{ ...mac, connection: 'offline' }],
  },
  update: { ...base, update: { status: 'ready', version: '0.2.0' } },
  needsPermission: { ...onMac, pasteOutcome: 'copied-needs-permission' },
  pasteFellBack: { ...base, pasteOutcome: 'copied' },
  manyLaptops: {
    ...base,
    laptops: [
      mac,
      { id: 'studio', name: 'Studio laptop', flavour: 'vinegar', connection: 'offline' },
      { id: 'spare', name: 'Spare ThinkPad', flavour: 'mustard', connection: 'connected' },
    ],
    clips: [
      mockClip('text', 'Notes from the Tuesday call are in the shared folder', 'there', 1),
      mockClip(
        'link',
        'https://docs.rs/iroh/latest/iroh/endpoint/struct.Endpoint.html',
        { name: 'Studio laptop', flavour: 'vinegar', isThisLaptop: false },
        6,
      ),
      mockClip(
        'code',
        'git rebase --onto main feature~3 feature',
        { name: 'Spare ThinkPad', flavour: 'mustard', isThisLaptop: false },
        31,
      ),
      mockClip('text', 'Order 2 boxes of A5 card, 300 gsm', 'here', 62),
    ],
  },
  scripts: {
    ...base,
    laptops: [{ ...mac, name: 'Anindita’s very long laptop name' }],
    clips: [
      mockClip('text', 'कल शाम छह बजे स्टेशन पर मिलते हैं, टिकट मेरे पास हैं', 'there', 0),
      mockClip('text', 'কাল সন্ধ্যায় স্টেশনে দেখা হবে, টিকিট আমার কাছে আছে', 'here', 3),
      mockClip('text', 'نلتقي غدًا عند البوابة الشمالية في السادسة والنصف مساءً', 'there', 9),
      mockClip('text', 'Lunch 🍜 then the ferry ⛴️ 👩‍👩‍👧‍👦', 'here', 12),
      mockClip('link', 'https://github.com@login.example.net/session?next=home', 'there', 25),
      mockClip('text', '<img src=x onerror=alert(1)><b>not bold</b>', 'here', 58),
    ],
  },
  pairingCode: {
    ...unpaired,
    pairing: {
      nearby,
      code: { text: 'R4T9WHK', expiresAt: 0, locked: false },
      completed: null,
    },
  },
  pairingAlone: {
    ...unpaired,
    pairing: {
      nearby: [],
      code: { text: 'R4T9WHK', expiresAt: 0, locked: false },
      completed: null,
    },
  },
  settingsApps: {
    ...base,
    shortcutProblem: 'types',
    settings: {
      ...base.settings,
      excludedApps: [],
      recordedApps: [{ id: 'keepassxc', name: 'KeePassXC' }],
    },
  },
  pairingLocked: {
    ...unpaired,
    pairing: {
      nearby: [],
      code: { text: 'R4T9WHK', expiresAt: 0, locked: true },
      completed: null,
    },
  },
  paired: { ...base, clips: [], pairing: { nearby: [], code: null, completed: 'mac' } },
} satisfies Record<string, Scenario>;

export const incoming: readonly (readonly [ClipKind, string])[] = [
  ['text', 'The spare key is with the neighbour at number 9'],
  ['link', 'https://www.rust-lang.org/learn'],
  ['colour', '#4F7D1F'],
  ['code', 'cargo clippy --all-targets -- -D warnings'],
  ['text', 'Dentist moved to Thursday at 11'],
];
