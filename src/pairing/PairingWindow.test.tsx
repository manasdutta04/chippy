import { render, screen } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { expect, it, vi } from 'vitest';
import { PairingProvider } from '../core/context';
import type { PairingCore, PairingState } from '../core/types';
import { createMockCore } from '../dev/mock-core';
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

it('does not mention colours that the installed app does not show yet', () => {
  const { platform, pairing } = scenarios.paired;
  const state: PairingState = {
    platform,
    pairing,
    thisLaptop: { name: 'ThinkPad' },
    laptops: [{ id: 'mac', name: 'MacBook' }],
  };
  open(scenarios.paired, { getSnapshot: () => state });
  expect(screen.getByRole('heading', { name: 'Paired with MacBook' })).toBeTruthy();
  expect(screen.queryByText(/colour/)).toBeNull();
});
