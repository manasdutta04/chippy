import { Channel, invoke } from '@tauri-apps/api/core';
import type { PanelCore, PanelMove, PanelState } from './types';

type PanelEvent = { readonly type: 'state'; readonly state: PanelState } | PanelMove;

/** Connects the panel to the Rust core. The commands are in `src-tauri/src/panel.rs`. */
export async function connectPanel(): Promise<PanelCore> {
  const listeners = new Set<() => void>();
  const moves = new Set<(move: PanelMove) => void>();
  let latest: PanelState | null = null;
  let lastMove: PanelMove | null = null;
  let lastHeight = 0;

  const events = new Channel<PanelEvent>((event) => {
    if (event.type === 'state') {
      latest = event.state;
      for (const listener of listeners) listener();
      return;
    }
    lastMove = event;
    for (const listener of moves) listener(event);
  });
  const first = await invoke<PanelState>('watch_panel', { events });

  return {
    // A change can overtake the first answer, and is newer.
    getSnapshot: () => latest ?? first,
    subscribe(listener) {
      listeners.add(listener);
      return () => {
        listeners.delete(listener);
      };
    },
    onPanelMove(listener) {
      moves.add(listener);
      // The panel may have been opened before anything here was listening.
      if (lastMove?.type === 'shown') listener(lastMove);
      return () => {
        moves.delete(listener);
      };
    },
    setPanelHeight(height) {
      if (height === lastHeight) return;
      lastHeight = height;
      void invoke('set_panel_height', { height });
    },
    hidePanel: () => void invoke('hide_panel'),

    readClip: (id, maxChars) => invoke('read_clip', { id, maxChars }),
    pasteClip: (id) => invoke('paste_clip', { id }),
    copyClip: (id) => invoke('copy_clip', { id }),
    removeClip: (id) => void invoke('remove_clip', { id }),
    undoRemove: () => void invoke('undo_remove'),
    setPaused: (paused) => void invoke('set_paused', { paused }),
    dismissTooLarge: () => void invoke('dismiss_too_large'),
    quit: () => void invoke('quit_chippy'),

    openPairing: () => void invoke('add_laptop'),
    openSettings: () => void invoke('open_settings'),
    openSystemSettings: (setting) => void invoke('open_system_settings', { setting }),
  };
}
