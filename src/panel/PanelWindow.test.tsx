import { act, render, screen } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { expect, it, vi } from 'vitest';
import { CoreProvider } from '../core/context';
import { createMockCore } from '../dev/mock-core';
import { scenarios } from '../dev/scenarios';
import { PanelWindow } from './PanelWindow';

function start() {
  const core = createMockCore(scenarios.connected);
  const setPanelHeight = vi.spyOn(core, 'setPanelHeight');
  const { container } = render(
    <CoreProvider core={core}>
      <PanelWindow />
    </CoreProvider>,
  );
  const phase = () => container.querySelector('.panel-frame')?.getAttribute('data-phase');
  return { core, setPanelHeight, phase, user: userEvent.setup() };
}

const selected = () => screen.getByRole('option', { selected: true });
const rows = () => screen.getAllByRole('option');

it('is drawn while hidden, so it is there the moment it opens', () => {
  const { core, phase } = start();
  expect(phase()).toBe('hidden');
  expect(rows()).toHaveLength(6);
  act(() => core.receive('text', 'Arrived while hidden'));
  expect(rows()[0]?.textContent).toContain('Arrived while hidden');
  act(() => core.showPanel());
  expect(phase()).toBe('open');
});

it('closes when the shell says so, and starts afresh the next time', async () => {
  vi.useFakeTimers({ shouldAdvanceTime: true });
  const { core, phase, user } = start();
  act(() => core.showPanel());
  await user.keyboard('{ArrowDown}{ArrowDown}');
  expect(selected()).toBe(rows()[2]);

  await user.keyboard('{Escape}');
  expect(phase()).toBe('closing');
  act(() => void vi.advanceTimersByTime(100));
  expect(phase()).toBe('hidden');
  expect(selected()).toBe(rows()[0]);
  vi.useRealTimers();
});

it('fits a display that is too small for its full height', () => {
  const fits = () => document.documentElement.style.getPropertyValue('--panel-fits');
  document.documentElement.style.removeProperty('--panel-fits');
  const { core } = start();
  expect(fits()).toBe('');
  act(() => core.showPanel());
  expect(fits()).toBe('460px');
});

it('tells the shell its height whenever what it shows changes', () => {
  const height = vi.spyOn(HTMLElement.prototype, 'offsetHeight', 'get').mockReturnValue(348);
  const { core, setPanelHeight } = start();
  expect(setPanelHeight).toHaveBeenLastCalledWith(348);
  height.mockReturnValue(396);
  act(() => core.receive('text', 'One more row'));
  expect(setPanelHeight).toHaveBeenLastCalledWith(396);
});
