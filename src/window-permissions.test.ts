import { expect, it } from 'vitest';
import capability from '../src-tauri/capabilities/pairing.json';
import config from '../src-tauri/tauri.conf.json';

it('lets a window run only code that ships with Chippy', () => {
  const policy = config.app.security.csp;
  expect(policy).toContain("default-src 'none'");
  expect(policy).toContain("script-src 'self';");
  expect(policy).not.toMatch(/unsafe|https:|\*|data:/);
});

it('gives a window its own few commands and nothing from Tauri itself', () => {
  expect(config.app.security.capabilities).toEqual([capability.identifier]);
  expect(capability.windows).toEqual(['pairing']);
  expect(capability.permissions.filter((name) => !name.startsWith('allow-'))).toEqual([]);
  expect(capability.permissions.filter((name) => name.includes(':'))).toEqual([]);
});
