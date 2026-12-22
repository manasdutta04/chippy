import { act, render, screen } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { expect, it, vi } from 'vitest';
import { PairingProvider } from '../core/context';
import type { PairingCore } from '../core/types';
import { createMockCore, MOCK_CODE } from '../dev/mock-core';
import { scenarios, type Scenario } from '../dev/scenarios';
import { PairingWindow } from './PairingWindow';

function open(scenario: Scenario, change: Partial<PairingCore> = {}) {
  const core: PairingCore = { ...createMockCore(scenario), ...change };
  const onClose = vi.fn();
  render(
    <PairingProvider core={core}>
      <PairingWindow onClose={onClose} autoFocus />
    </PairingProvider>,
  );
  return { user: userEvent.setup(), onClose };
}

it('leaves the title and closing to the window on the first screen only', async () => {
  const { user, onClose } = open(scenarios.pairingCode);
  expect(screen.queryByRole('button', { name: 'Back' })).toBeNull();
  await user.click(screen.getByRole('button', { name: 'Studio laptop' }));
  await user.click(screen.getByRole('button', { name: 'Back' }));
  expect(screen.getByText('Or type the code from')).toBeTruthy();
  expect(onClose).not.toHaveBeenCalled();
});

it('closes with Escape from any screen', async () => {
  const { user, onClose } = open(scenarios.pairingCode);
  await user.click(screen.getByRole('button', { name: 'Studio laptop' }));
  await user.keyboard('{Escape}');
  expect(onClose).toHaveBeenCalledOnce();
});

it('closes with Escape before anything has the focus', async () => {
  const { user, onClose } = open(scenarios.pairingCode);
  expect(document.activeElement).toBe(document.body);
  await user.keyboard('{Escape}');
  expect(onClose).toHaveBeenCalledOnce();
});

it('says why a code stopped working and offers a new one', async () => {
  const startPairing = vi.fn();
  const { user } = open(scenarios.pairingLocked, { startPairing });
  expect(screen.getByText(/typed wrong three times/)).toBeTruthy();
  expect(screen.queryByText('R4T')).toBeNull();
  await user.click(screen.getByRole('button', { name: 'Get a new code' }));
  expect(startPairing).toHaveBeenCalledOnce();
});

it('says so when no invitation could be copied', async () => {
  const copyInvitation = vi.fn<PairingCore['copyInvitation']>();
  copyInvitation.mockRejectedValueOnce(null).mockResolvedValueOnce(undefined);
  const { user } = open(scenarios.unpairedNearby, { copyInvitation });
  await user.click(screen.getByRole('button', { name: 'Laptops on different networks' }));
  await user.click(screen.getByRole('button', { name: 'Copy invitation' }));
  expect(await screen.findByText(/Couldn’t copy an invitation/)).toBeTruthy();
  await user.click(screen.getByRole('button', { name: 'Copy invitation' }));
  expect(await screen.findByRole('button', { name: 'Invitation copied' })).toBeTruthy();
  expect(screen.queryByText(/Couldn’t copy/)).toBeNull();
});

it('says which colour marks which laptop once they are paired', () => {
  open(scenarios.paired);
  expect(screen.getByRole('heading', { name: 'Paired with MacBook' })).toBeTruthy();
  expect(screen.getByText('Sea Salt')).toBeTruthy();
  expect(screen.getByText('Paprika')).toBeTruthy();
});

it('pairs using only the keyboard, after a wrong code', async () => {
  const { user, onClose } = open(scenarios.unpairedNearby);
  screen.getByRole('button', { name: 'MacBook' }).focus();
  await user.keyboard('{Enter}');
  await user.keyboard('AAAA222');
  expect(
    await screen.findByText('That code didn’t match. Check the other laptop and try again.'),
  ).toBeTruthy();
  await user.keyboard(MOCK_CODE.toLowerCase());
  expect(await screen.findByRole('heading', { name: 'Paired with MacBook' })).toBeTruthy();
  expect(screen.getByText(/Press Ctrl\+Alt\+V to see what you copied/)).toBeTruthy();
  expect(screen.getByText(/starts when you log in/)).toBeTruthy();
  await user.keyboard('{Enter}');
  expect(onClose).toHaveBeenCalledOnce();
});

it('stops taking codes after three wrong tries', async () => {
  const { user } = open(scenarios.unpairedNearby);
  await user.click(screen.getByRole('button', { name: 'MacBook' }));
  const input = screen.getByRole('textbox');
  for (const code of ['AAAA222', 'BBBB333', 'CCCC444']) {
    await user.type(input, code);
    await vi.waitFor(() => expect(input).toHaveProperty('value', ''));
  }
  expect(await screen.findByText(/Too many tries/)).toBeTruthy();
  expect(input).toHaveProperty('readOnly', true);
});

it('says what may be in the way once nothing was found for a while', async () => {
  vi.useFakeTimers({ shouldAdvanceTime: true });
  const openSystemSettings = vi.fn();
  const { user } = open(scenarios.pairingAlone, { openSystemSettings });
  expect(screen.getByText(/Nothing found on this network yet/)).toBeTruthy();
  expect(screen.queryByRole('button', { name: 'Open firewall settings' })).toBeNull();
  act(() => void vi.advanceTimersByTime(11_000));
  expect(screen.getByText(/A firewall must let Chippy through/)).toBeTruthy();
  await user.click(screen.getByRole('button', { name: 'Open firewall settings' }));
  expect(openSystemSettings).toHaveBeenCalledExactlyOnceWith('firewall');
  vi.useRealTimers();
});

it('points to the icon when the shortcut does not work', () => {
  open({ ...scenarios.paired, opensWith: null, startsAtLogin: false });
  expect(
    screen.getByText('Click Chippy’s icon in the taskbar to see what you copied.'),
  ).toBeTruthy();
  expect(screen.queryByText(/log in/)).toBeNull();
});
