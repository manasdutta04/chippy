import { useId, useState, type ReactNode } from 'react';
import { useCore, useSnapshot } from '../core/context';
import type { Snapshot, ThemePreference } from '../core/types';
import { Icon } from '../ui/Icon';
import { LaptopSettings } from './LaptopSettings';
import { ShortcutField } from './ShortcutField';
import './settings.css';

function Group({ title, children }: { title: string; children: ReactNode }) {
  const id = `settings-${title.toLowerCase()}`;
  return (
    <section className="group" aria-labelledby={id}>
      <h2 id={id}>{title}</h2>
      <div className="group-body">{children}</div>
    </section>
  );
}

const themes: readonly { value: ThemePreference; label: string }[] = [
  { value: 'system', label: 'System' },
  { value: 'light', label: 'Light' },
  { value: 'dark', label: 'Dark' },
];

function updateText({ update }: Snapshot): string {
  switch (update.status) {
    case 'idle':
      return '';
    case 'checking':
      return 'Checking for updates';
    case 'current':
      return 'You have the latest version.';
    case 'ready':
      return `Version ${update.version} is ready.`;
  }
}

export function Settings() {
  const core = useCore();
  const snapshot = useSnapshot();
  const { settings, update } = snapshot;
  const themeName = useId();
  const [cleared, setCleared] = useState(false);
  const [copied, setCopied] = useState(false);

  return (
    <main className="settings" data-platform={snapshot.platform}>
      <h1 className="visually-hidden">Chippy settings</h1>

      <Group title="Laptops">
        <LaptopSettings />
      </Group>

      <Group title="Shortcut">
        <div className="setting">
          <span>Open Chippy</span>
          <ShortcutField />
        </div>
      </Group>

      <Group title="Privacy">
        <p>Never record copies from these apps</p>
        <p className="muted setting-help">
          Chippy already skips anything an app marks as private. Some password managers don’t
          mark what you copy, so keep yours in this list.
        </p>
        <ul className="apps">
          {settings.excludedApps.map((app) => (
            <li key={app.id}>
              <span>{app.name}</span>
              <button
                type="button"
                className="icon-button"
                aria-label={`Remove ${app.name}`}
                onClick={() => core.removeExcludedApp(app.id)}
              >
                <Icon name="close" />
              </button>
            </li>
          ))}
        </ul>
        <button type="button" className="action" onClick={() => void core.chooseExcludedApp()}>
          Add an app
        </button>
        <div className="setting setting-apart">
          <span>
            History
            <span className="meta setting-detail">
              Up to 6 clips, kept in memory and gone when you quit
            </span>
          </span>
          <button
            type="button"
            className="action"
            disabled={snapshot.clips.length === 0}
            onClick={() => {
              core.clearHistory();
              setCleared(true);
            }}
          >
            {cleared && snapshot.clips.length === 0 ? 'Cleared' : 'Clear'}
          </button>
        </div>
      </Group>

      <Group title="General">
        <label className="setting">
          <span>Start at login</span>
          <input
            type="checkbox"
            role="switch"
            className="switch"
            checked={settings.startAtLogin}
            onChange={(event) => core.setStartAtLogin(event.currentTarget.checked)}
          />
        </label>
        <fieldset className="setting">
          <legend className="visually-hidden">Theme</legend>
          <span aria-hidden="true">Theme</span>
          <span className="choices">
            {themes.map(({ value, label }) => (
              <label key={value} className="choice">
                <input
                  type="radio"
                  name={themeName}
                  className="visually-hidden"
                  checked={settings.theme === value}
                  onChange={() => core.setTheme(value)}
                />
                {label}
              </label>
            ))}
          </span>
        </fieldset>
      </Group>

      <Group title="About">
        <div className="setting">
          <span>
            Chippy {snapshot.version}
            <span className="meta setting-detail" role="status">
              {updateText(snapshot)}
            </span>
          </span>
          {update.status === 'ready' ? (
            <button type="button" className="action" onClick={() => core.installUpdate()}>
              Restart to update
            </button>
          ) : (
            <button
              type="button"
              className="action"
              disabled={update.status === 'checking'}
              onClick={() => core.checkForUpdates()}
            >
              Check for updates
            </button>
          )}
        </div>
        <div className="setting">
          <span>
            Diagnostics
            <span className="meta setting-detail">Never includes anything you copied</span>
          </span>
          <button
            type="button"
            className="action"
            onClick={() => void core.copyDiagnostics().then(() => setCopied(true))}
          >
            {copied ? 'Copied' : 'Copy'}
          </button>
        </div>
      </Group>
    </main>
  );
}
