import { useEffect, useState } from 'react';
import { useSettingsCore } from '../core/context';
import type { ExcludedApp } from '../core/types';

/**
 * Adds an app to ignore, chosen from the ones that are open. That way it can be added
 * before anything was ever copied from it.
 */
export function AppPicker({ startOpen = false }: { startOpen?: boolean }) {
  const core = useSettingsCore();
  const [apps, setApps] = useState<readonly ExcludedApp[] | null>(null);

  const open = async () => setApps(await core.openApps().catch(() => []));
  useEffect(() => {
    if (startOpen) void core.openApps().then(setApps);
  }, [core, startOpen]);
  const close = () => setApps(null);

  if (!apps) {
    return (
      <button type="button" className="action" onClick={() => void open()}>
        Add an app
      </button>
    );
  }

  return (
    <div
      className="app-picker"
      onKeyDown={(event) => {
        if (event.key !== 'Escape') return;
        event.preventDefault();
        close();
      }}
    >
      {apps.length === 0 ? (
        <p className="muted">
          No other app is open. Open the one you want to add, then try again.
        </p>
      ) : (
        <>
          <p className="muted">Choose one of the apps that are open.</p>
          <ul aria-label="Apps that are open">
            {apps.map((app, index) => (
              <li key={app.id}>
                <button
                  type="button"
                  className="app-choice"
                  autoFocus={index === 0}
                  onClick={() => {
                    core.ignoreApp(app, true);
                    close();
                  }}
                >
                  {app.name}
                </button>
              </li>
            ))}
          </ul>
        </>
      )}
      <button
        type="button"
        className="action action-quiet"
        autoFocus={apps.length === 0}
        onClick={close}
      >
        Cancel
      </button>
    </div>
  );
}
