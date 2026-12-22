import { expect, it } from 'vitest';
import { createMockCore } from '../dev/mock-core';
import { mac, scenarios, type Scenario } from '../dev/scenarios';
import type { PanelCore } from '../core/types';
import { currentNotice } from './notice';

const noticeFor = (scenario: Scenario, without: readonly (keyof PanelCore)[] = []) => {
  const all: PanelCore = createMockCore(scenario);
  const kept = Object.entries(all).filter(([name]) => !without.some((left) => left === name));
  const core = Object.fromEntries(kept) as unknown as PanelCore;
  return currentNotice(core.getSnapshot(), core);
};

it('says nothing when everything works', () => {
  expect(noticeFor(scenarios.connected)).toBeNull();
  expect(noticeFor(scenarios.connecting)).toBeNull();
});

it('uses the wording from the spec', () => {
  expect(noticeFor(scenarios.offline)?.text).toBe(
    'MacBook is offline. New clips will wait for it.',
  );
  expect(noticeFor(scenarios.paused)?.text).toBe(
    'Sync is paused. Nothing you copy is being shared.',
  );
  expect(noticeFor(scenarios.tooLarge)?.text).toBe(
    'This clip is too large to sync. It’s still on this laptop.',
  );
});

it('names every laptop that is offline', () => {
  const offline = { ...mac, connection: 'offline' } as const;
  const laptops = [offline, { ...offline, id: 'b', name: 'Studio laptop' }];
  expect(noticeFor({ ...scenarios.connected, laptops })?.text).toBe(
    'MacBook and Studio laptop are offline. New clips will wait for them.',
  );
});

it('puts what stops Chippy working ahead of everything else', () => {
  expect(noticeFor({ ...scenarios.paused, clipboardBlocked: true })?.id).toBe('clipboard');
  expect(noticeFor({ ...scenarios.update, paused: true })?.id).toBe('paused');
  expect(noticeFor(scenarios.firewall)?.id).toBe('firewall');
});

it('says so when the shortcut cannot open Chippy, after everything else', () => {
  expect(noticeFor(scenarios.shortcutInUse)?.text).toBe(
    'Another app uses Ctrl+Alt+V, so it can’t open Chippy. Use the icon instead.',
  );
  expect(noticeFor(scenarios.shortcutTypes)?.text).toContain('types a character');
  expect(noticeFor({ ...scenarios.offline, shortcutProblem: 'in-use' })?.id).toBe('offline');
});

it('offers a button only for what the core can do', () => {
  const blocked = scenarios.clipboardBlocked;
  expect(noticeFor(blocked)?.action?.label).toBe('Open settings');
  // The installed app cannot open the system's settings yet.
  const notice = noticeFor(blocked, ['openSystemSettings']);
  expect(notice?.text).toContain('Privacy & Security');
  expect(notice?.action).toBeUndefined();
});
