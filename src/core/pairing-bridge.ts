import { Channel, invoke } from '@tauri-apps/api/core';
import type { PairingCore, PairingState } from './types';

/** Connects the pairing window to the Rust core. The commands are in `src-tauri/src/pairing.rs`. */
export async function connectPairing(): Promise<PairingCore> {
  const listeners = new Set<() => void>();
  let latest: PairingState | null = null;
  const changes = new Channel<PairingState>((next) => {
    latest = next;
    for (const listener of listeners) listener();
  });
  const first = await invoke<PairingState>('watch_pairing', { changes });

  return {
    // A change can overtake the first answer, and is newer.
    getSnapshot: () => latest ?? first,
    subscribe(listener) {
      listeners.add(listener);
      return () => {
        listeners.delete(listener);
      };
    },
    startPairing: () => void invoke('start_pairing'),
    joinNearby: (laptopId, code) => invoke('join_nearby', { laptopId, code }),
    copyInvitation: () => invoke('copy_invitation'),
    acceptInvitation: (invitation) => invoke('accept_invitation', { invitation }),
    openSystemSettings: (setting) => void invoke('open_system_settings', { setting }),
  };
}

export const closePairingWindow = () => void invoke('close_pairing');
