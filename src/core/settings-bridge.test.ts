import type { Channel } from '@tauri-apps/api/core';
import { mockIPC } from '@tauri-apps/api/mocks';
import { expect, it, vi } from 'vitest';
import { createMockCore } from '../dev/mock-core';
import { scenarios } from '../dev/scenarios';
import { connectSettings } from './settings-bridge';
import type { SettingsState } from './types';

const state = (version: string): SettingsState => ({
  ...createMockCore(scenarios.connected).getSnapshot(),
  version,
});

it('keeps the newest state and passes each choice on by name', async () => {
  const calls: [string, unknown][] = [];
  let changes: Channel<SettingsState> | undefined;
  mockIPC((command, args) => {
    calls.push([command, args]);
    if (command === 'watch_settings') {
      ({ changes } = args as { changes: Channel<SettingsState> });
      return state('first');
    }
    return command === 'set_shortcut' ? 'in-use' : null;
  });
  const core = await connectSettings();
  expect(core.getSnapshot().version).toBe('first');
  const listener = vi.fn();
  core.subscribe(listener);
  changes?.onmessage(state('second'));
  expect(listener).toHaveBeenCalledOnce();
  expect(core.getSnapshot().version).toBe('second');

  const shortcut = { modifiers: ['ctrl', 'shift'], code: 'KeyB' } as const;
  expect(await core.setShortcut(shortcut)).toBe('in-use');
  core.renameLaptop(null, 'Desk');
  core.setFlavour('abc', 'mustard');
  core.ignoreApp({ id: 'notes.exe', name: 'Notes' }, true);
  core.setTheme('dark');
  core.setStartAtLogin(false);
  expect(calls.slice(1)).toEqual([
    ['set_shortcut', { shortcut }],
    ['rename_laptop', { id: null, name: 'Desk' }],
    ['set_flavour', { id: 'abc', flavour: 'mustard' }],
    ['ignore_app', { id: 'notes.exe', name: 'Notes', ignored: true }],
    ['set_theme', { theme: 'dark' }],
    ['set_start_at_login', { enabled: false }],
  ]);
  // Not built yet, so the window must not offer them.
  expect(core.checkForUpdates).toBeUndefined();
  expect(core.copyDiagnostics).toBeUndefined();
});
