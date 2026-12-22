import { render, screen } from '@testing-library/react';
import { expect, it } from 'vitest';
import pairingShape from '../../src-tauri/shapes/pairing.json';
import panelShape from '../../src-tauri/shapes/panel.json';
import settingsShape from '../../src-tauri/shapes/settings.json';
import { createMockCore } from '../dev/mock-core';
import { scenarios } from '../dev/scenarios';
import { PairingWindow } from '../pairing/PairingWindow';
import { Panel } from '../panel/Panel';
import { Settings } from '../settings/Settings';
import { PairingProvider, PanelProvider, SettingsProvider } from './context';
import type { PairingState, PanelState, SettingsState } from './types';

// These files are what the Rust side sends, checked by its own tests. Drawing each window from
// them catches a field that one side has and the other does not.
const mock = createMockCore(scenarios.connected);

it('draws the panel from what the app sends', () => {
  const state = panelShape as unknown as PanelState;
  render(
    <PanelProvider core={{ ...mock, getSnapshot: () => state }}>
      <Panel onClose={() => undefined} />
    </PanelProvider>,
  );
  expect(screen.getAllByRole('option')).toHaveLength(2);
  expect(screen.getByText('https://example.net/a b')).toBeTruthy();
  expect(screen.getByText('Hidden, looks like a password or key')).toBeTruthy();
  expect(
    screen.getByText('This clip is too large to sync. It’s still on this laptop.'),
  ).toBeTruthy();
});

it('draws the settings from what the app sends', () => {
  const state = settingsShape as unknown as SettingsState;
  render(
    <SettingsProvider core={{ ...mock, getSnapshot: () => state }}>
      <Settings />
    </SettingsProvider>,
  );
  expect(screen.getByRole('textbox', { name: 'Name of this laptop' })).toHaveProperty(
    'value',
    'ThinkPad',
  );
  expect(screen.getByText('Offline')).toBeTruthy();
  expect(screen.getByText(/these password managers: KeePassXC/)).toBeTruthy();
  expect(screen.getByRole('button', { name: 'Remove Notes' })).toBeTruthy();
  expect(screen.getByRole('button', { name: 'Ignore again' })).toBeTruthy();
  expect(screen.getByText(/Ctrl\+Alt\+V types a character/)).toBeTruthy();
  expect(screen.getByRole('switch')).toHaveProperty('checked', true);
  expect(screen.getByText('Chippy 0.1.0')).toBeTruthy();
});

it('draws the window for adding a laptop from what the app sends', () => {
  const state = pairingShape as unknown as PairingState;
  render(
    <PairingProvider core={{ ...mock, getSnapshot: () => state }}>
      <PairingWindow onClose={() => undefined} />
    </PairingProvider>,
  );
  expect(screen.getByRole('heading', { name: 'Paired with MacBook' })).toBeTruthy();
  expect(screen.getByText('Paprika')).toBeTruthy();
  expect(screen.getByText(/Press Ctrl\+Alt\+V to see what you copied/)).toBeTruthy();
  expect(screen.getByText(/starts when you log in/)).toBeTruthy();
});
