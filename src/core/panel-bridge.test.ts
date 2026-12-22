import type { Channel } from '@tauri-apps/api/core';
import { mockIPC } from '@tauri-apps/api/mocks';
import { expect, it, vi } from 'vitest';
import { scenarios } from '../dev/scenarios';
import { connectPanel } from './panel-bridge';
import type { PanelMove, PanelState } from './types';

type Event = { type: 'state'; state: PanelState } | PanelMove;

const state = (name: string): PanelState => ({
  ...scenarios.connected,
  thisLaptop: { name, flavour: 'sea-salt' },
});

function connect(early: readonly Event[] = []) {
  const calls: [string, unknown][] = [];
  let events: Channel<Event> | undefined;
  mockIPC((command, args) => {
    calls.push([command, args]);
    if (command !== 'watch_panel') return null;
    ({ events } = args as { events: Channel<Event> });
    for (const event of early) events.onmessage(event);
    return state('older');
  });
  const send = (event: Event) => events?.onmessage(event);
  return connectPanel().then((core) => ({ core, calls, send }));
}

it('keeps the newest state, even when a change overtakes the first answer', async () => {
  const { core, send } = await connect([{ type: 'state', state: state('newer') }]);
  expect(core.getSnapshot().thisLaptop.name).toBe('newer');

  const listener = vi.fn();
  const stop = core.subscribe(listener);
  send({ type: 'state', state: state('newest') });
  expect(listener).toHaveBeenCalledOnce();
  expect(core.getSnapshot().thisLaptop.name).toBe('newest');
  stop();
  send({ type: 'state', state: state('unheard') });
  expect(listener).toHaveBeenCalledOnce();
});

it('tells a late listener that the panel is already open, but not that it was closed', async () => {
  const shown: PanelMove = { type: 'shown', maxHeight: 400 };
  const { core, send } = await connect([shown]);
  const listener = vi.fn();
  core.onPanelMove(listener);
  expect(listener).toHaveBeenCalledExactlyOnceWith(shown);
  send({ type: 'closing' });
  send({ type: 'hidden' });
  expect(listener).toHaveBeenCalledTimes(3);

  const late = vi.fn();
  core.onPanelMove(late);
  expect(late).not.toHaveBeenCalled();
  // A move is not a change of state.
  expect(core.getSnapshot().thisLaptop.name).toBe('older');
});

it('reports a height once, and asks for clips by their ID', async () => {
  const { core, calls } = await connect();
  core.setPanelHeight(300);
  core.setPanelHeight(300);
  core.setPanelHeight(348);
  await core.readClip('7', 20_000);
  core.openPairing();
  core.openSettings();
  core.openSystemSettings?.('firewall');
  expect(calls.slice(1)).toEqual([
    ['set_panel_height', { height: 300 }],
    ['set_panel_height', { height: 348 }],
    ['read_clip', { id: '7', maxChars: 20_000 }],
    ['add_laptop', {}],
    ['open_settings', {}],
    ['open_system_settings', { setting: 'firewall' }],
  ]);
  // The installed app cannot update itself yet, so the panel must not offer it.
  expect(core.installUpdate).toBeUndefined();
});
