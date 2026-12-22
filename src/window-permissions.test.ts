import { readdirSync, readFileSync } from 'node:fs';
import { expect, it } from 'vitest';
import pairing from '../src-tauri/capabilities/pairing.json';
import panel from '../src-tauri/capabilities/panel.json';
import settings from '../src-tauri/capabilities/settings.json';
import config from '../src-tauri/tauri.conf.json';

const capabilities = [pairing, panel, settings];

it('lets a window run only code that ships with Chippy', () => {
  const policy = config.app.security.csp;
  expect(policy).toContain("default-src 'none'");
  expect(policy).toContain("script-src 'self';");
  expect(policy).not.toMatch(/unsafe|https:|\*|data:/);
});

it('gives each window its own few commands and nothing from Tauri itself', () => {
  const files = capabilities.map(({ identifier }) => `${identifier}.json`).sort();
  expect(readdirSync('src-tauri/capabilities').sort()).toEqual(files);
  expect(config.app.security.capabilities).toEqual(
    capabilities.map(({ identifier }) => identifier),
  );
  for (const capability of capabilities) {
    expect(capability.windows).toEqual([capability.identifier]);
    expect(capability.permissions.filter((name) => !name.startsWith('allow-'))).toEqual([]);
    expect(capability.permissions.filter((name) => name.includes(':'))).toEqual([]);
  }
  // Only the window for adding a laptop can pair, only the panel can read a clip, and only
  // the settings window can change a setting. Two of them may point to the system's settings.
  const lists = capabilities.map(({ permissions }) => permissions);
  const shared = lists.flat().filter((name, index, all) => all.indexOf(name) !== index);
  expect(shared).toEqual(['allow-open-system-settings']);
  expect(settings.permissions).not.toContain('allow-open-system-settings');
});

it('allows exactly the commands that exist', () => {
  const list = /const COMMANDS: &\[&str\] = &\[([^\]]*)\]/.exec(
    readFileSync('src-tauri/build.rs', 'utf8'),
  );
  const commands = [...(list?.[1] ?? '').matchAll(/"(\w+)"/g)].map(([, name]) => name);
  const allowed = capabilities.flatMap(({ permissions }) =>
    permissions.map((name) => name.replace('allow-', '').replaceAll('-', '_')),
  );
  expect(commands.length).toBeGreaterThan(0);
  expect([...new Set(allowed)].sort()).toEqual(commands.sort());
});
