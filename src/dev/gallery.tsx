import { StrictMode, useEffect, useState, type ReactNode } from 'react';
import { createRoot } from 'react-dom/client';
import { CoreProvider, PairingProvider } from '../core/context';
import type { Connection, Core, PairingCore, PairingState } from '../core/types';
import { PairingWindow } from '../pairing/PairingWindow';
import { Panel, type PanelStart } from '../panel/Panel';
import { PanelWindow } from '../panel/PanelWindow';
import { Settings } from '../settings/Settings';
import { createMockCore, MOCK_CODE } from './mock-core';
import { incoming, scenarios, type Scenario } from './scenarios';
import '../styles/tokens.css';
import '../styles/base.css';
import '../ui/ui.css';
import './gallery.css';

type Theme = 'light' | 'dark';

interface Entry {
  readonly id: string;
  readonly title: string;
  readonly scenario: Scenario;
  readonly start?: PanelStart;
  readonly textScale?: '2';
  /** Shown the way the installed app shows it for now, without the panel around it. */
  readonly ownWindow?: boolean;
}

const studio = { id: 'studio', name: 'Studio laptop' };

const groups: readonly { title: string; entries: readonly Entry[] }[] = [
  {
    title: 'Everyday',
    entries: [
      { id: 'connected', title: 'Connected, on Windows', scenario: scenarios.connected },
      {
        id: 'connected-mac',
        title: 'Connected, on a Mac',
        scenario: scenarios.connectedMac,
        start: { selectedIndex: 2 },
      },
      {
        id: 'preview-text',
        title: 'Space held on text',
        scenario: scenarios.connected,
        start: { previewing: true },
      },
      {
        id: 'preview-code',
        title: 'Space held on code',
        scenario: scenarios.connected,
        start: { previewing: true, selectedIndex: 2 },
      },
      {
        id: 'preview-secret',
        title: 'Space held on a likely secret',
        scenario: scenarios.connected,
        start: { previewing: true, selectedIndex: 3 },
      },
      {
        id: 'menu',
        title: 'Menu open',
        scenario: scenarios.connected,
        start: { menuOpen: true },
      },
      { id: 'one-clip', title: 'One clip', scenario: scenarios.oneClip },
      { id: 'many-laptops', title: 'Four laptops', scenario: scenarios.manyLaptops },
      { id: 'scripts', title: 'Scripts and long names', scenario: scenarios.scripts },
    ],
  },
  {
    title: 'States',
    entries: [
      { id: 'unpaired', title: 'First launch', scenario: scenarios.unpaired },
      { id: 'empty', title: 'Paired, no clips yet', scenario: scenarios.empty },
      { id: 'connecting', title: 'Connecting', scenario: scenarios.connecting },
      { id: 'offline', title: 'Laptop offline', scenario: scenarios.offline },
      { id: 'paused', title: 'Paused', scenario: scenarios.paused },
      { id: 'too-large', title: 'Clip too large', scenario: scenarios.tooLarge },
      {
        id: 'clipboard-blocked',
        title: 'Clipboard permission missing',
        scenario: scenarios.clipboardBlocked,
      },
      { id: 'firewall', title: 'Blocked by a firewall', scenario: scenarios.firewall },
      { id: 'update', title: 'Update available', scenario: scenarios.update },
    ],
  },
  {
    title: 'Pairing',
    entries: [
      {
        id: 'pair-start',
        title: 'Add a laptop',
        scenario: scenarios.pairingCode,
        start: { pairing: { name: 'start' } },
      },
      {
        id: 'pair-code',
        title: 'Type the code',
        scenario: scenarios.unpairedNearby,
        start: { pairing: { name: 'enter-code', laptop: studio } },
      },
      {
        id: 'pair-wrong',
        title: 'Wrong code',
        scenario: scenarios.unpairedNearby,
        start: { pairing: { name: 'enter-code', laptop: studio, failed: 'wrong-code' } },
      },
      {
        id: 'pair-locked',
        title: 'Typed wrong too often',
        scenario: scenarios.pairingLocked,
        start: { pairing: { name: 'start' } },
      },
      {
        id: 'pair-invite',
        title: 'Different networks',
        scenario: scenarios.unpaired,
        start: { pairing: { name: 'invitation' } },
      },
      { id: 'paired', title: 'Paired', scenario: scenarios.paired },
      {
        id: 'own-window',
        title: 'In its own window',
        scenario: scenarios.pairingCode,
        ownWindow: true,
      },
      {
        id: 'own-window-paired',
        title: 'Paired, in its own window',
        scenario: scenarios.paired,
        ownWindow: true,
      },
    ],
  },
  {
    title: '200% text',
    entries: [
      {
        id: 'large-connected',
        title: 'Clips',
        scenario: scenarios.connected,
        textScale: '2',
      },
      { id: 'large-offline', title: 'Offline', scenario: scenarios.offline, textScale: '2' },
      {
        id: 'large-pair-start',
        title: 'Add a laptop',
        scenario: scenarios.pairingCode,
        start: { pairing: { name: 'start' } },
        textScale: '2',
      },
      {
        id: 'large-pair-code',
        title: 'Type the code',
        scenario: scenarios.unpairedNearby,
        start: { pairing: { name: 'enter-code', laptop: studio } },
        textScale: '2',
      },
      {
        id: 'large-pairing',
        title: 'Add a laptop',
        scenario: scenarios.pairingCode,
        start: { pairing: { name: 'start' } },
        textScale: '2',
      },
    ],
  },
];

const query = new URLSearchParams(location.search);
const only = query.get('only')?.split(',');
const themes: readonly Theme[] =
  query.get('theme') === 'dark'
    ? ['dark']
    : query.get('theme') === 'light'
      ? ['light']
      : ['light', 'dark'];

function Backdrop({ theme, children }: { theme: Theme; children: ReactNode }) {
  return (
    <div className="backdrop" data-theme={theme}>
      {children}
    </div>
  );
}

/** The installed app does not give laptops a flavour yet. */
function withoutFlavours(core: Core): PairingCore {
  const { platform, thisLaptop, laptops, pairing } = core.getSnapshot();
  const state: PairingState = {
    platform,
    thisLaptop: { name: thisLaptop.name },
    laptops: laptops.map(({ id, name }) => ({ id, name })),
    pairing,
  };
  return { ...core, getSnapshot: () => state };
}

function Specimen({ entry, theme }: { entry: Entry; theme: Theme }) {
  const [core] = useState(() => createMockCore(entry.scenario));
  const [pairingCore] = useState(() => withoutFlavours(core));
  return (
    <CoreProvider core={core}>
      <Backdrop theme={theme}>
        <div
          className="window"
          data-platform={entry.scenario.platform}
          data-text-scale={entry.textScale}
        >
          {entry.ownWindow ? (
            <PairingProvider core={pairingCore}>
              <PairingWindow onClose={() => undefined} />
            </PairingProvider>
          ) : (
            <Panel onClose={() => undefined} {...(entry.start && { start: entry.start })} />
          )}
        </div>
      </Backdrop>
    </CoreProvider>
  );
}

function SettingsSpecimen({ theme }: { theme: Theme }) {
  const [core] = useState(() => createMockCore(scenarios.manyLaptops));
  return (
    <CoreProvider core={core}>
      <Backdrop theme={theme}>
        <div className="window window-settings" data-platform="windows">
          <Settings />
        </div>
      </Backdrop>
    </CoreProvider>
  );
}

const connections: readonly Connection[] = ['connected', 'connecting', 'offline'];

function Playground() {
  const [scenario, setScenario] = useState<Scenario>(scenarios.connected);
  const [core, setCore] = useState(() => createMockCore(scenario));
  const [theme, setTheme] = useState<Theme>('light');
  const [visible, setVisible] = useState(true);
  const [received, setReceived] = useState(0);

  useEffect(() => core.onPanelHidden(() => setVisible(false)), [core]);

  const load = (next: Scenario) => {
    setScenario(next);
    setCore(createMockCore(next));
    setVisible(true);
  };
  const receive = (from: 'here' | 'there') => {
    const clip = incoming[received % incoming.length];
    if (clip) core.receive(clip[0], clip[1], from);
    setReceived(received + 1);
  };

  return (
    <section className="playground" id="playground">
      <div className="controls">
        <h2>Playground</h2>
        <p>
          Click the panel, then use the keyboard. The pairing code is {MOCK_CODE}. In settings,
          Ctrl+Alt+T counts as taken.
        </p>
        <div>
          <button type="button" onClick={() => receive('there')}>
            Clip from MacBook
          </button>
          <button type="button" onClick={() => receive('here')}>
            Copy here
          </button>
          <button type="button" onClick={() => setVisible(true)} disabled={visible}>
            Open panel
          </button>
        </div>
        <div>
          {connections.map((connection) => (
            <button
              key={connection}
              type="button"
              onClick={() => core.setConnection(connection)}
            >
              {connection}
            </button>
          ))}
        </div>
        <div>
          <button type="button" onClick={() => load(scenarios.connected)}>
            Windows
          </button>
          <button type="button" onClick={() => load(scenarios.needsPermission)}>
            Mac without paste permission
          </button>
          <button type="button" onClick={() => load(scenarios.unpairedNearby)}>
            First launch
          </button>
          <button type="button" onClick={() => setTheme(theme === 'light' ? 'dark' : 'light')}>
            Switch theme
          </button>
        </div>
      </div>
      <Backdrop theme={theme}>
        <div className="playground-stage">
          {visible && (
            <CoreProvider core={core} key={scenario.platform + String(scenario.laptops.length)}>
              <div className="window" data-platform={scenario.platform}>
                <PanelWindow />
              </div>
            </CoreProvider>
          )}
        </div>
      </Backdrop>
    </section>
  );
}

function Gallery() {
  return (
    <main className="gallery">
      {!only && <Playground />}
      {groups.map(({ title, entries }) => {
        const shown = entries.filter(({ id }) => !only || only.includes(id));
        if (shown.length === 0) return null;
        return (
          <section key={title}>
            <h2>{title}</h2>
            <div className="specimens">
              {shown.map((entry) => (
                <figure key={entry.id} id={entry.id}>
                  <figcaption>{entry.title}</figcaption>
                  {themes.map((theme) => (
                    <Specimen key={theme} entry={entry} theme={theme} />
                  ))}
                </figure>
              ))}
            </div>
          </section>
        );
      })}
      {(!only || only.includes('settings')) && (
        <section>
          <h2>Settings</h2>
          <div className="specimens">
            {themes.map((theme) => (
              <SettingsSpecimen key={theme} theme={theme} />
            ))}
          </div>
        </section>
      )}
    </main>
  );
}

const root = document.getElementById('root');
if (root) {
  createRoot(root).render(
    <StrictMode>
      <Gallery />
    </StrictMode>,
  );
}
