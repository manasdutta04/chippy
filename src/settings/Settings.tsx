import { useEffect, useId, useState, type ReactNode } from 'react';
import { useSettingsCore, useSettingsState } from '../core/context';
import { formatList } from '../core/format';
import type { SettingsState, ThemePreference } from '../core/types';
import { AppPicker } from './AppPicker';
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

function updateText({ update }: SettingsState): string {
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

interface SettingsProps {
  /** Where to begin. The gallery uses this to show what normally needs a click. */
  start?: { readonly isPickingApp?: boolean };
}

export function Settings({ start = {} }: SettingsProps) {
  const core = useSettingsCore();
  const snapshot = useSettingsState();
  const { settings, update } = snapshot;
  // The installed app cannot update itself or collect diagnostics yet.
  const { checkForUpdates, installUpdate, copyDiagnostics } = core;
  const themeName = useId();
  const [cleared, setCleared] = useState(false);
  const [copied, setCopied] = useState(false);

  // On the whole window, because nothing has the focus when it opens. A field that uses Esc
  // for itself says so by handling the key first.
  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key !== 'Escape' || event.defaultPrevented || event.isComposing) return;
      event.preventDefault();
      core.close();
    };
    window.addEventListener('keydown', onKeyDown);
    return () => window.removeEventListener('keydown', onKeyDown);
  }, [core]);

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
          Chippy already skips anything an app marks as private
          {settings.passwordManagers.length > 0 &&
            `, and these password managers: ${formatList(settings.passwordManagers)}`}
          . Some apps don’t mark what you copy, so add yours.
        </p>
        <ul className="apps" aria-label="Apps you added">
          {settings.excludedApps.map((app) => (
            <li key={app.id}>
              <span>{app.name}</span>
              <button
                type="button"
                className="icon-button"
                aria-label={`Remove ${app.name}`}
                onClick={() => core.ignoreApp(app, false)}
              >
                <Icon name="close" />
              </button>
            </li>
          ))}
        </ul>
        <AppPicker startOpen={start.isPickingApp ?? false} />
        {settings.recordedApps.length > 0 && (
          <>
            <p className="setting-apart">Recorded, because you chose so</p>
            <ul className="apps" aria-label="Password managers that are recorded">
              {settings.recordedApps.map((app) => (
                <li key={app.id}>
                  <span>{app.name}</span>
                  <button
                    type="button"
                    className="action action-quiet"
                    onClick={() => core.ignoreApp(app, true)}
                  >
                    Ignore again
                  </button>
                </li>
              ))}
            </ul>
          </>
        )}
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
            disabled={!snapshot.hasClips}
            onClick={() => {
              core.clearHistory();
              setCleared(true);
            }}
          >
            {cleared && !snapshot.hasClips ? 'Cleared' : 'Clear'}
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
          {update.status === 'ready' && installUpdate && (
            <button type="button" className="action" onClick={installUpdate}>
              Restart to update
            </button>
          )}
          {update.status !== 'ready' && checkForUpdates && (
            <button
              type="button"
              className="action"
              disabled={update.status === 'checking'}
              onClick={checkForUpdates}
            >
              Check for updates
            </button>
          )}
        </div>
        {copyDiagnostics && (
          <div className="setting">
            <span>
              Diagnostics
              <span className="meta setting-detail">Never includes anything you copied</span>
            </span>
            <button
              type="button"
              className="action"
              onClick={() => void copyDiagnostics().then(() => setCopied(true))}
            >
              {copied ? 'Copied' : 'Copy'}
            </button>
          </div>
        )}
      </Group>
    </main>
  );
}
