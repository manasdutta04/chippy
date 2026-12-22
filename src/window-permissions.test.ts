import { readdirSync, readFileSync } from 'node:fs';
import { expect, it } from 'vitest';
import pairing from '../src-tauri/capabilities/pairing.json';
import panel from '../src-tauri/capabilities/panel.json';
import config from '../src-tauri/tauri.conf.json';

const capabilities = [pairing, panel];

it('lets a window run only code that ships with Chippy', () => {
  const policy = config.app.security.csp;
  expect(policy).toContain("default-src 'none'");
  expect(policy).toContain("script-src 'self';");
  expect(policy).not.toMatch(/unsafe|https:|\*|data:/);
});

it('gives each window its own few commands and nothing from Tauri itself', () => {
  expect(readdirSync('src-tauri/capabilities').sort()).toEqual(['pairing.json', 'panel.json']);
  expect(config.app.security.capabilities).toEqual(
    capabilities.map(({ identifier }) => identifier),
  );
  for (const capability of capabilities) {
    expect(capability.windows).toEqual([capability.identifier]);
    expect(capability.permissions.filter((name) => !name.startsWith('allow-'))).toEqual([]);
    expect(capability.permissions.filter((name) => name.includes(':'))).toEqual([]);
  }
  // Only the window for adding a laptop can pair, and only the panel can read a clip.
  const shared = pairing.permissions.filter((name) => panel.permissions.includes(name));
  expect(shared).toEqual([]);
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
  expect(allowed.sort()).toEqual(commands.sort());
});
