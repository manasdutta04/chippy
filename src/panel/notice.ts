import { formatList, formatShortcut } from '../core/format';
import type { PanelCore, PanelState } from '../core/types';

export interface Notice {
  readonly id: string;
  readonly text: string;
  /** Problems stop something from working. The rest is information. */
  readonly problem: boolean;
  readonly action?: { readonly label: string; readonly run: () => void };
}

/** A button, if the core can do what it is for. */
function action(label: string, run: (() => void) | undefined) {
  return run ? { action: { label, run } } : {};
}

/** The one thing most worth saying right now. Two notices are never stacked. */
export function currentNotice(snapshot: PanelState, core: PanelCore): Notice | null {
  const { openSystemSettings, installUpdate } = core;
  const open = (setting: 'clipboard' | 'firewall') =>
    openSystemSettings && (() => openSystemSettings(setting));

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
      ...action('Open settings', open('clipboard')),
    };
  }

  if (snapshot.firewallBlocked) {
    return {
      id: 'firewall',
      problem: true,
      text: 'A firewall is blocking Chippy on this network. Allow it to start syncing again.',
      ...action('Open settings', open('firewall')),
    };
  }

  if (snapshot.showTooLarge) {
    return {
      id: 'too-large',
      problem: false,
      text: 'This clip is too large to sync. It’s still on this laptop.',
      ...action('OK', () => core.dismissTooLarge()),
    };
  }

  if (snapshot.paused) {
    return {
      id: 'paused',
      problem: false,
      text: 'Sync is paused. Nothing you copy is being shared.',
      ...action('Resume', () => core.setPaused(false)),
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
      ...action('Restart to update', installUpdate),
    };
  }

  if (snapshot.shortcutProblem) {
    const keys = formatShortcut(snapshot.shortcut, snapshot.platform);
    return {
      id: 'shortcut',
      problem: false,
      text:
        snapshot.shortcutProblem === 'in-use'
          ? `Another app uses ${keys}, so it can’t open Chippy. Use the icon instead.`
          : `${keys} types a character on this keyboard, so it can’t open Chippy. Use the icon instead.`,
    };
  }

  return null;
}
