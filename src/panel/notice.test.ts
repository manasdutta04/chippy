import { expect, it } from 'vitest';
import { createMockCore } from '../dev/mock-core';
import { mac, scenarios, type Scenario } from '../dev/scenarios';
import { currentNotice } from './notice';

const noticeFor = (scenario: Scenario) => currentNotice(createMockCore(scenario).getSnapshot());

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
