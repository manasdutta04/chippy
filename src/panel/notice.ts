import { formatList } from '../core/format';
import type { Core, Snapshot } from '../core/types';

export interface Notice {
  readonly id: string;
  readonly text: string;
  /** Problems stop something from working. The rest is information. */
  readonly problem: boolean;
  readonly action?: { readonly label: string; readonly run: (core: Core) => void };
}

/** The one thing most worth saying right now. Two notices are never stacked. */
export function currentNotice(snapshot: Snapshot): Notice | null {
  if (snapshot.clipboardBlocked) {
    if (snapshot.platform === 'windows') {
      return {
        id: 'clipboard',
        problem: true,
        text: 'Chippy can’t see what you copy. Close other clipboard apps and try again.',
      };
    }
    return {
      id: 'clipboard',
      problem: true,
      text: 'Chippy can’t see what you copy. Allow it in Privacy & Security.',
      action: { label: 'Open settings', run: (core) => core.openSystemSettings('clipboard') },
    };
  }

  if (snapshot.firewallBlocked) {
    return {
      id: 'firewall',
      problem: true,
      text: 'A firewall is blocking Chippy on this network. Allow it to start syncing again.',
      action: { label: 'Open settings', run: (core) => core.openSystemSettings('firewall') },
    };
  }

  if (snapshot.showTooLarge) {
    return {
      id: 'too-large',
      problem: false,
      text: 'This clip is too large to sync. It’s still on this laptop.',
      action: { label: 'OK', run: (core) => core.dismissTooLarge() },
    };
  }

  if (snapshot.paused) {
    return {
      id: 'paused',
      problem: false,
      text: 'Sync is paused. Nothing you copy is being shared.',
      action: { label: 'Resume', run: (core) => core.setPaused(false) },
    };
  }

  const offline = snapshot.laptops.filter(({ connection }) => connection === 'offline');
  if (offline.length > 0) {
    const names = formatList(offline.map(({ name }) => name));
    return {
      id: 'offline',
      problem: false,
      text:
        offline.length === 1
          ? `${names} is offline. New clips will wait for it.`
          : `${names} are offline. New clips will wait for them.`,
    };
  }

  if (snapshot.update.status === 'ready') {
    return {
      id: 'update',
      problem: false,
      text: `Version ${snapshot.update.version} is ready.`,
      action: { label: 'Restart to update', run: (core) => core.installUpdate() },
    };
  }

  return null;
}
