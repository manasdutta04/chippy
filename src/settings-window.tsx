import { isTauri } from '@tauri-apps/api/core';
import { SettingsProvider } from './core/context';
import { loadMock } from './core/load';
import { connectSettings } from './core/settings-bridge';
import { followTheme } from './core/theme';
import { draw, leaveOutTheBrowserMenu } from './mount';
import { Settings } from './settings/Settings';

if (isTauri()) {
  leaveOutTheBrowserMenu();
  // The app tells every window which theme the user chose, as if the system had.
  followTheme();
  const core = await connectSettings();
  draw(
    <SettingsProvider core={core}>
      <Settings />
    </SettingsProvider>,
  );
} else {
  const core = await loadMock();
  followTheme(() => core.getSnapshot().settings.theme, core.subscribe);
  draw(
    <SettingsProvider core={core}>
      <Settings />
    </SettingsProvider>,
  );
}
