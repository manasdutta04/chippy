import { Channel, invoke } from '@tauri-apps/api/core';
import type { SettingsCore, SettingsState } from './types';

/** Connects the settings window to the Rust core. The commands are in `src-tauri/src/settings.rs`. */
export async function connectSettings(): Promise<SettingsCore> {
  const listeners = new Set<() => void>();
  let latest: SettingsState | null = null;
  const changes = new Channel<SettingsState>((next) => {
    latest = next;
    for (const listener of listeners) listener();
  });
  const first = await invoke<SettingsState>('watch_settings', { changes });

  return {
    // A change can overtake the first answer, and is newer.
    getSnapshot: () => latest ?? first,
    subscribe(listener) {
      listeners.add(listener);
      return () => {
        listeners.delete(listener);
      };
    },
    renameLaptop: (id, name) => void invoke('rename_laptop', { id, name }),
    setFlavour: (id, flavour) => void invoke('set_flavour', { id, flavour }),
    removeLaptop: (id) => void invoke('remove_laptop', { id }),
    setShortcut: (shortcut) => invoke('set_shortcut', { shortcut }),
    openApps: () => invoke('open_apps'),
    ignoreApp: ({ id, name }, ignored) => void invoke('ignore_app', { id, name, ignored }),
    clearHistory: () => void invoke('clear_history'),
    setStartAtLogin: (enabled) => void invoke('set_start_at_login', { enabled }),
    setTheme: (theme) => void invoke('set_theme', { theme }),
    close: () => void invoke('close_settings'),
  };
}
