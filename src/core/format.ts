import type { Flavour, Modifier, Platform, Shortcut } from './types';

const MINUTE = 60_000;
const HOUR = 60 * MINUTE;
const DAY = 24 * HOUR;

/** Short age for a clip row. Negative ages, from a clock that moved, read as "just now". */
export function formatAge(ageMs: number): string {
  if (ageMs < MINUTE) return 'just now';
  if (ageMs < HOUR) return `${Math.floor(ageMs / MINUTE)} min`;
  if (ageMs < DAY) return `${Math.floor(ageMs / HOUR)} hr`;
  const days = Math.floor(ageMs / DAY);
  return days === 1 ? '1 day' : `${days} days`;
}

export function formatCountdown(ms: number): string {
  const seconds = Math.max(0, Math.ceil(ms / 1000));
  return `${Math.floor(seconds / 60)}:${String(seconds % 60).padStart(2, '0')}`;
}

/** "A", "A and B", "A, B and C" */
export function formatList(items: readonly string[]): string {
  if (items.length < 2) return items[0] ?? '';
  return `${items.slice(0, -1).join(', ')} and ${items.at(-1) ?? ''}`;
}

export interface LinkParts {
  readonly before: string;
  readonly host: string;
  readonly after: string;
}

/**
 * Splits a link so the host can be emphasised. The host comes from the URL parser, not from
 * a guess at the text, so `https://bank.com@evil.test` emphasises `evil.test`.
 */
export function splitLink(link: string): LinkParts | null {
  if (!URL.canParse(link) || !new URL(link).host) return null;
  const start = link.indexOf('//') + 2;
  const end = link.slice(start).search(/[/?#\\]/);
  const authority = end === -1 ? link.slice(start) : link.slice(start, start + end);
  const hostStart = start + authority.lastIndexOf('@') + 1;
  const hostEnd = start + authority.length;
  const before = link.slice(0, hostStart);
  return {
    before: before === 'https://' ? '' : before,
    host: link.slice(hostStart, hostEnd),
    after: link.slice(hostEnd),
  };
}

/** Clip text is untrusted, so only a plain hex colour is ever allowed near a style. */
export function parseHexColour(text: string): string | null {
  const value = text.trim();
  return /^#(?:[\da-f]{3,4}|[\da-f]{6}|[\da-f]{8})$/i.test(value) ? value : null;
}

export const flavourNames: Record<Flavour, string> = {
  'sea-salt': 'Sea Salt',
  paprika: 'Paprika',
  vinegar: 'Vinegar',
  mustard: 'Mustard',
};

const modifierOrder: readonly Modifier[] = ['ctrl', 'alt', 'shift', 'meta'];
const modifierLabels: Record<Platform, Record<Modifier, string>> = {
  macos: { ctrl: 'Control', alt: 'Option', shift: 'Shift', meta: 'Command' },
  windows: { ctrl: 'Ctrl', alt: 'Alt', shift: 'Shift', meta: 'Win' },
};

function formatKeyCode(code: string): string {
  if (code.startsWith('Key')) return code.slice(3);
  if (code.startsWith('Digit')) return code.slice(5);
  if (code.startsWith('Arrow')) return code.slice(5);
  return code;
}

export function shortcutKeys(shortcut: Shortcut, platform: Platform): string[] {
  const modifiers = modifierOrder.filter((modifier) => shortcut.modifiers.includes(modifier));
  return [
    ...modifiers.map((modifier) => modifierLabels[platform][modifier]),
    formatKeyCode(shortcut.code),
  ];
}

export function formatShortcut(shortcut: Shortcut, platform: Platform): string {
  return shortcutKeys(shortcut, platform).join('+');
}

export function thisLaptopLabel(platform: Platform): string {
  return platform === 'macos' ? 'This Mac' : 'This laptop';
}

export function pasteKeys(platform: Platform): string {
  return platform === 'macos' ? 'Cmd+V' : 'Ctrl+V';
}
