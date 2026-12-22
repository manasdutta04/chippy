import { describe, expect, it } from 'vitest';
import {
  formatAge,
  formatCountdown,
  formatList,
  formatShortcut,
  parseHexColour,
  splitLink,
} from './format';

const MINUTE = 60_000;

describe('formatAge', () => {
  it.each([
    [-5 * MINUTE, 'just now'],
    [59_999, 'just now'],
    [MINUTE, '1 min'],
    [59 * MINUTE, '59 min'],
    [60 * MINUTE, '1 hr'],
    [23 * 60 * MINUTE, '23 hr'],
    [24 * 60 * MINUTE, '1 day'],
    [49 * 60 * MINUTE, '2 days'],
  ])('%i ms is "%s"', (age, text) => {
    expect(formatAge(age)).toBe(text);
  });
});

it('counts down in minutes and seconds and stops at zero', () => {
  expect(formatCountdown(120_000)).toBe('2:00');
  expect(formatCountdown(61_500)).toBe('1:02');
  expect(formatCountdown(-1)).toBe('0:00');
});

it('joins names the way people write them', () => {
  expect(formatList(['A'])).toBe('A');
  expect(formatList(['A', 'B'])).toBe('A and B');
  expect(formatList(['A', 'B', 'C'])).toBe('A, B and C');
});

describe('splitLink', () => {
  it('drops https:// and finds the host', () => {
    expect(splitLink('https://github.com/tauri-apps/tauri')).toEqual({
      before: '',
      host: 'github.com',
      after: '/tauri-apps/tauri',
    });
  });

  it('keeps http:// visible', () => {
    expect(splitLink('http://example.com')?.before).toBe('http://');
  });

  it('emphasises the real host, not one hidden in the user name', () => {
    expect(splitLink('https://bank.com@evil.test/login')?.host).toBe('evil.test');
    expect(splitLink('https://evil.test\\@bank.com/')?.host).toBe('evil.test');
  });

  it.each(['not a link', 'mailto:a@example.com', 'https://'])('leaves "%s" alone', (text) => {
    expect(splitLink(text)).toBeNull();
  });
});

it('accepts only plain hex colours', () => {
  expect(parseHexColour(' #C8432B ')).toBe('#C8432B');
  expect(parseHexColour('#abc')).toBe('#abc');
  expect(parseHexColour('#abcde')).toBeNull();
  expect(parseHexColour('#fff;background:url(//evil.test)')).toBeNull();
});

it('names shortcut keys for each platform', () => {
  const shortcut = { modifiers: ['alt', 'ctrl'], code: 'KeyV' } as const;
  expect(formatShortcut(shortcut, 'windows')).toBe('Ctrl+Alt+V');
  expect(formatShortcut(shortcut, 'macos')).toBe('Control+Option+V');
});
