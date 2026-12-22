import type { Channel } from '@tauri-apps/api/core';
import { mockIPC } from '@tauri-apps/api/mocks';
import { expect, it, vi } from 'vitest';
import { scenarios } from '../dev/scenarios';
import { connectPairing } from './pairing-bridge';
import type { PairingState } from './types';

const state = (name: string): PairingState => ({
  platform: 'windows',
  thisLaptop: { name, flavour: 'sea-salt' },
  laptops: [],
  pairing: scenarios.unpaired.pairing,
  opensWith: null,
  startsAtLogin: false,
});

it('keeps the newest state, even when a change overtakes the first answer', async () => {
  let changes: Channel<PairingState> | undefined;
  mockIPC((command, args) => {
    expect(command).toBe('watch_pairing');
    ({ changes } = args as { changes: Channel<PairingState> });
    changes.onmessage(state('newer'));
    return state('older');
  });
  const core = await connectPairing();
  expect(core.getSnapshot().thisLaptop.name).toBe('newer');

  const listener = vi.fn();
  const stop = core.subscribe(listener);
  changes?.onmessage(state('newest'));
  expect(listener).toHaveBeenCalledOnce();
  expect(core.getSnapshot().thisLaptop.name).toBe('newest');
  stop();
  changes?.onmessage(state('unheard'));
  expect(listener).toHaveBeenCalledOnce();
});
