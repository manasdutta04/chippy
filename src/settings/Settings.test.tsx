import { render, screen } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { expect, it } from 'vitest';
import { CoreProvider } from '../core/context';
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
  expect(core.getSnapshot().settings.shortcut.code).toBe('KeyV');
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
