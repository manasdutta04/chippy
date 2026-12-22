import { readFileSync } from 'node:fs';
import { describe, expect, it } from 'vitest';
import { FLAVOURS } from '../core/types';

const css = readFileSync('src/styles/tokens.css', 'utf8');

function readTheme(selector: string): Map<string, string> {
  const start = css.indexOf(selector);
  const block = css.slice(start, css.indexOf('}', start));
  return new Map(
    [...block.matchAll(/--([\w-]+): (#[\da-f]{6});/g)].map(([, name = '', value = '']) => [
      name,
      value,
    ]),
  );
}

function luminance(hex: string): number {
  const channel = (at: number) => {
    const value = parseInt(hex.slice(at, at + 2), 16) / 255;
    return value <= 0.04045 ? value / 12.92 : ((value + 0.055) / 1.055) ** 2.4;
  };
  return 0.2126 * channel(1) + 0.7152 * channel(3) + 0.0722 * channel(5);
}

function contrast(a: string, b: string): number {
  const [dark = 0, light = 0] = [luminance(a), luminance(b)].sort((x, y) => x - y);
  return (light + 0.05) / (dark + 0.05);
}

const surfaces = ['surface', 'surface-hover', 'surface-selected', 'surface-pressed'];

describe.each([
  ['light', "[data-theme='light']"],
  ['dark', "[data-theme='dark']"],
])('%s theme', (_, selector) => {
  const theme = readTheme(selector);
  const colour = (name: string) => {
    const value = theme.get(name);
    if (!value) throw new Error(`--${name} is missing`);
    return value;
  };

  it.each(surfaces)('text is readable on %s', (surface) => {
    expect(contrast(colour('text'), colour(surface))).toBeGreaterThanOrEqual(4.5);
    expect(contrast(colour('text-muted'), colour(surface))).toBeGreaterThanOrEqual(4.5);
  });

  it.each(FLAVOURS)('%s stands out on every surface', (flavour) => {
    for (const surface of surfaces) {
      const ratio = contrast(colour(`flavour-${flavour}`), colour(surface));
      expect(ratio, surface).toBeGreaterThanOrEqual(3);
    }
  });
});

it('keeps raw colours out of component styles', () => {
  for (const file of [
    'src/styles/base.css',
    'src/ui/ui.css',
    'src/panel/panel.css',
    'src/pairing/pairing.css',
    'src/settings/settings.css',
  ]) {
    expect(readFileSync(file, 'utf8'), file).not.toMatch(
      /#[\da-f]{3,8}\b|\b(?:rgb|hsl|oklch)a?\(/i,
    );
  }
});
