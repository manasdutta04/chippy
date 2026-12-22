import { render, screen, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { expect, it, vi } from 'vitest';
import { CoreProvider, SettingsProvider } from '../core/context';
import type { SettingsCore } from '../core/types';
import { createMockCore } from '../dev/mock-core';
import { scenarios } from '../dev/scenarios';
import { Settings } from './Settings';

function open() {
  const core = createMockCore(scenarios.connected);
  render(
    <CoreProvider core={core}>
      <Settings />
    </CoreProvider>,
  );
  return { core, user: userEvent.setup() };
}

it('says when another app has the shortcut and keeps the old one', async () => {
  const { core, user } = open();
  await user.click(screen.getByRole('button', { name: /^Shortcut:/ }));
  await user.keyboard('{Control>}{Alt>}t{/Alt}{/Control}');
  expect(
    await screen.findByText('Another app uses Ctrl+Alt+T. Choose a different one.'),
  ).toBeTruthy();
  expect(core.getSnapshot().shortcut.code).toBe('KeyV');
});

it('saves a new shortcut', async () => {
  const { user } = open();
  await user.click(screen.getByRole('button', { name: /^Shortcut:/ }));
  await user.keyboard('{Control>}{Shift>}b{/Shift}{/Control}');
  expect(await screen.findByText('Ctrl+Shift+B')).toBeTruthy();
});

it('asks before removing a laptop, with keeping it as the default', async () => {
  const { core, user } = open();
  await user.click(screen.getByRole('button', { name: 'Remove MacBook' }));
  expect(document.activeElement).toBe(screen.getByRole('button', { name: 'Keep' }));
  expect(core.getSnapshot().laptops).toHaveLength(1);
  await user.click(screen.getByRole('button', { name: 'Remove' }));
  expect(core.getSnapshot().laptops).toHaveLength(0);
});

it('renames a laptop and ignores an empty name', async () => {
  const { core, user } = open();
  const name = screen.getByRole('textbox', { name: 'Name of MacBook' });
  await user.clear(name);
  await user.keyboard('{Enter}');
  expect(core.getSnapshot().laptops[0]?.name).toBe('MacBook');
  await user.clear(name);
  await user.type(name, 'Desk Mac{Enter}');
  expect(core.getSnapshot().laptops[0]?.name).toBe('Desk Mac');
});

it('says when the shortcut would type a character', async () => {
  const { core, user } = open();
  vi.spyOn(core, 'setShortcut').mockResolvedValue('types');
  await user.click(screen.getByRole('button', { name: /^Shortcut:/ }));
  await user.keyboard('{Control>}{Alt>}q{/Alt}{/Control}');
  expect(
    await screen.findByText(
      'Ctrl+Alt+Q types a character on this keyboard. Choose a different one.',
    ),
  ).toBeTruthy();
});

it('adds an app from the ones that are open, and removes it again', async () => {
  const { core, user } = open();
  const added = () => core.getSnapshot().settings.excludedApps.map(({ name }) => name);
  expect(added()).toEqual(['Journal']);
  await user.click(screen.getByRole('button', { name: 'Add an app' }));
  const offered = within(await screen.findByRole('list', { name: 'Apps that are open' }));
  expect(offered.getAllByRole('button').map((button) => button.textContent)).toEqual([
    'Brave Browser',
    'Dashlane',
    'Notepad',
    'Windows Terminal',
  ]);
  await user.click(offered.getByRole('button', { name: 'Dashlane' }));
  expect(added()).toEqual(['Journal', 'Dashlane']);
  expect(screen.queryByRole('list', { name: 'Apps that are open' })).toBeNull();
  await user.click(screen.getByRole('button', { name: 'Remove Dashlane' }));
  expect(added()).toEqual(['Journal']);
});

it('closes the app list with Esc, and the window with the next one', async () => {
  const { core, user } = open();
  const close = vi.spyOn(core, 'close');
  await user.click(screen.getByRole('button', { name: 'Add an app' }));
  await screen.findByRole('list', { name: 'Apps that are open' });
  await user.keyboard('{Escape}');
  expect(screen.queryByRole('list', { name: 'Apps that are open' })).toBeNull();
  expect(close).not.toHaveBeenCalled();
  await user.keyboard('{Escape}');
  expect(close).toHaveBeenCalledOnce();
});

it('names the password managers it ignores, and lets one be ignored again', async () => {
  const core = createMockCore(scenarios.settingsApps);
  render(
    <CoreProvider core={core}>
      <Settings />
    </CoreProvider>,
  );
  expect(screen.getByText(/these password managers: 1Password, Bitwarden,/)).toBeTruthy();
  // The keys in use do not work on this keyboard, and the window says so without being asked.
  expect(screen.getByText(/Ctrl\+Alt\+V types a character on this keyboard/)).toBeTruthy();
  await userEvent.setup().click(screen.getByRole('button', { name: 'Ignore again' }));
  expect(core.getSnapshot().settings.recordedApps).toEqual([]);
});

it('leaves out updates and diagnostics while the app cannot do them', () => {
  const all = createMockCore(scenarios.connected);
  const missing = ['checkForUpdates', 'installUpdate', 'copyDiagnostics'];
  const kept = Object.entries(all).filter(([name]) => !missing.includes(name));
  render(
    <SettingsProvider core={Object.fromEntries(kept) as unknown as SettingsCore}>
      <Settings />
    </SettingsProvider>,
  );
  expect(screen.getByText('Chippy 0.1.0')).toBeTruthy();
  expect(screen.queryByRole('button', { name: 'Check for updates' })).toBeNull();
  expect(screen.queryByText('Diagnostics')).toBeNull();
});

it('clears the list only when there is something in it', async () => {
  const { core, user } = open();
  await user.click(screen.getByRole('button', { name: 'Clear' }));
  expect(core.getSnapshot().clips).toEqual([]);
  expect(screen.getByRole('button', { name: 'Cleared' })).toHaveProperty('disabled', true);
});
