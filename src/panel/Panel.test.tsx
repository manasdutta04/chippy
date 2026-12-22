import { act, render, screen, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { expect, it, vi } from 'vitest';
import { CoreProvider, PanelProvider } from '../core/context';
import type { PanelCore } from '../core/types';
import { createMockCore, MOCK_CODE } from '../dev/mock-core';
import { scenarios, type Scenario } from '../dev/scenarios';
import { Panel } from './Panel';

function open(scenario: Scenario = scenarios.connected) {
  const core = createMockCore(scenario);
  const paste = vi.spyOn(core, 'pasteClip');
  const onClose = vi.fn();
  render(
    <CoreProvider core={core}>
      <Panel onClose={onClose} autoFocus />
    </CoreProvider>,
  );
  const ids = core.getSnapshot().clips.map(({ id }) => id);
  return { core, paste, onClose, ids, user: userEvent.setup() };
}

const rows = () => screen.getAllByRole('option');
const selectedRow = () => screen.getByRole('option', { selected: true });

it('opens with the newest clip selected and pastes it with Enter', async () => {
  const { user, paste, onClose, ids } = open();
  expect(selectedRow()).toBe(rows()[0]);
  await user.keyboard('{Enter}');
  expect(paste).toHaveBeenCalledExactlyOnceWith(ids[0]);
  expect(onClose).toHaveBeenCalledOnce();
});

it('moves with the arrows, stops at the ends and pastes by number', async () => {
  const { user, paste, ids } = open();
  await user.keyboard('{ArrowUp}');
  expect(selectedRow()).toBe(rows()[0]);
  await user.keyboard('{ArrowDown}{ArrowDown}');
  expect(selectedRow()).toBe(rows()[2]);
  await user.keyboard('5');
  expect(paste).toHaveBeenCalledExactlyOnceWith(ids[4]);
});

it('keeps the selection on its clip when another one arrives', async () => {
  const { user, core, paste, ids } = open();
  act(() => core.receive('text', 'A newer clip'));
  expect(selectedRow()).toBe(rows()[1]);
  await user.keyboard('{Enter}');
  expect(paste).toHaveBeenCalledExactlyOnceWith(ids[0]);
});

it('stays open and says what to press when it cannot paste', async () => {
  const { user, onClose } = open(scenarios.needsPermission);
  await user.keyboard('{Enter}');
  expect(await screen.findByText('Copied. Press Cmd+V to paste.')).toBeTruthy();
  expect(screen.getByRole('button', { name: 'Let Chippy paste' })).toBeTruthy();
  expect(onClose).not.toHaveBeenCalled();
});

it('says so when a clip could not be copied or pasted', async () => {
  const { user, core, onClose } = open();
  vi.spyOn(core, 'pasteClip').mockRejectedValue(null);
  vi.spyOn(core, 'copyClip').mockRejectedValue(null);
  await user.keyboard('{Enter}');
  expect(await screen.findByText('Couldn’t copy that. Try again.')).toBeTruthy();
  expect(onClose).not.toHaveBeenCalled();
  await user.keyboard('c');
  expect(await screen.findByText('Couldn’t copy that. Try again.')).toBeTruthy();
});

it('opens the window for adding a laptop when there is one, and leaves out what is missing', async () => {
  const mock = createMockCore(scenarios.connected);
  const openPairing = vi.fn();
  const startPairing = vi.spyOn(mock, 'startPairing');
  const kept = Object.entries(mock).filter(([name]) => name !== 'openSettings');
  const core = { ...Object.fromEntries(kept), openPairing } as unknown as PanelCore;
  render(
    <PanelProvider core={core}>
      <Panel onClose={() => undefined} autoFocus />
    </PanelProvider>,
  );
  const user = userEvent.setup();
  await user.click(screen.getByRole('button', { name: 'Menu' }));
  expect(screen.queryByRole('menuitem', { name: 'Settings' })).toBeNull();
  await user.click(screen.getByRole('menuitem', { name: 'Add a laptop' }));
  expect(openPairing).toHaveBeenCalledOnce();
  expect(startPairing).not.toHaveBeenCalled();
  expect(screen.getAllByRole('option')).toHaveLength(6);
});

it('removes a clip, selects the next one and undoes', async () => {
  const { user, core, ids } = open();
  await user.keyboard('{ArrowDown}{Delete}');
  expect(core.getSnapshot().clips.map(({ id }) => id)).not.toContain(ids[1]);
  expect(selectedRow().id).toBe(`chip-${ids[2] ?? ''}`);
  await user.keyboard('{Control>}z{/Control}');
  expect(core.getSnapshot().clips.map(({ id }) => id)).toEqual(ids);
  expect(selectedRow().id).toBe(`chip-${ids[1] ?? ''}`);
});

it('shows a secret only while Space is held', async () => {
  const { user } = open();
  const secret = 'not-a-real-key-0000-0000-0000';
  expect(document.body.textContent).not.toContain(secret);
  await user.keyboard('{ArrowDown>3/}{ >}');
  expect(await screen.findByText(secret)).toBeTruthy();
  await user.keyboard('{/ }');
  expect(document.body.textContent).not.toContain(secret);
});

it('hides the full text when the window loses focus with Space still down', async () => {
  const { user } = open();
  await user.keyboard('{ >}');
  expect(screen.getByRole('region', { name: 'Full text' })).toBeTruthy();
  act(() => {
    window.dispatchEvent(new Event('blur'));
  });
  expect(screen.queryByRole('region', { name: 'Full text' })).toBeNull();
});

it('draws clip text as text, never as markup', () => {
  open(scenarios.scripts);
  expect(screen.getByText('<img src=x onerror=alert(1)><b>not bold</b>')).toBeTruthy();
  expect(document.querySelector('img')).toBeNull();
});

it('pauses with P, and the menu keeps its keys to itself', async () => {
  const { user, core, paste } = open();
  await user.keyboard('p');
  expect(core.getSnapshot().paused).toBe(true);
  await user.click(screen.getByRole('button', { name: 'Menu' }));
  const menu = within(screen.getByRole('menu'));
  await user.keyboard('{ArrowDown}1');
  expect(document.activeElement).toBe(menu.getByRole('menuitem', { name: 'Add a laptop' }));
  expect(paste).not.toHaveBeenCalled();
  await user.keyboard('{Escape}');
  expect(screen.queryByRole('menu')).toBeNull();
});

it('pairs from first launch using only the keyboard', async () => {
  const { user, core } = open(scenarios.unpairedNearby);
  await user.keyboard('{Enter}');
  screen.getByRole('button', { name: 'MacBook' }).focus();
  await user.keyboard('{Enter}');
  await user.keyboard('AAAA222');
  expect(
    await screen.findByText('That code didn’t match. Check the other laptop and try again.'),
  ).toBeTruthy();
  await user.keyboard(MOCK_CODE.toLowerCase());
  expect(await screen.findByRole('heading', { name: 'Paired with MacBook' })).toBeTruthy();
  await user.keyboard('{Enter}');
  expect(core.getSnapshot().pairing.completed).toBeNull();
  expect(screen.getByText('It will show up here.')).toBeTruthy();
});

it('stops taking codes after three wrong tries', async () => {
  const { user } = open(scenarios.unpairedNearby);
  await user.keyboard('{Enter}');
  await user.click(screen.getByRole('button', { name: 'MacBook' }));
  const input = screen.getByRole('textbox');
  for (const code of ['AAAA222', 'BBBB333', 'CCCC444']) {
    await user.type(input, code);
    await vi.waitFor(() => expect(input).toHaveProperty('value', ''));
  }
  expect(await screen.findByText(/Too many tries/)).toBeTruthy();
  expect(input).toHaveProperty('readOnly', true);
});
