import type { ClipKind, Core, Laptop, Snapshot } from '../core/types';
import { mockClip, type MockClip, type Scenario } from './scenarios';

const CODE_LIFETIME = 120_000;
const HISTORY_LIMIT = 6;
/** Any other code is treated as wrong. */
export const MOCK_CODE = 'K7M4QXP';
const MAX_TRIES = 3;

/** Extra controls for the gallery and tests. The app itself only sees `Core`. */
export interface MockCore extends Core {
  receive(kind: ClipKind, text: string, from?: 'here' | 'there'): void;
  setConnection(connection: Laptop['connection']): void;
  update(change: Partial<Omit<Snapshot, 'clips'>>): void;
  showPanel(): void;
  onPanelHidden(listener: () => void): () => void;
}

const wait = (ms: number) => new Promise((resolve) => setTimeout(resolve, ms));

/** A stand-in for the Rust core: same contract, everything in memory, nothing real. */
export function createMockCore(scenario: Scenario): MockCore {
  const { clips: initialClips, pasteOutcome = 'pasted', ...rest } = scenario;
  let clips: readonly MockClip[] = initialClips;
  const code = rest.pairing.code;
  let snapshot: Snapshot = {
    ...rest,
    clips,
    pairing: {
      ...rest.pairing,
      code: code && { ...code, expiresAt: Date.now() + 102_000 },
    },
  };
  let removed: { clip: MockClip; index: number } | null = null;
  let triesLeft = MAX_TRIES;
  const listeners = new Set<() => void>();
  const shown = new Set<() => void>();
  const hidden = new Set<() => void>();

  const listen = (set: Set<() => void>, listener: () => void) => {
    set.add(listener);
    return () => {
      set.delete(listener);
    };
  };
  const emit = (set: Set<() => void>) => {
    for (const listener of set) listener();
  };
  const update = (change: Partial<Snapshot>) => {
    snapshot = { ...snapshot, ...change };
    emit(listeners);
  };
  const setClips = (next: readonly MockClip[]) => {
    clips = next.slice(0, HISTORY_LIMIT);
    update({ clips });
  };
  const setPairing = (change: Partial<Snapshot['pairing']>) =>
    update({ pairing: { ...snapshot.pairing, ...change } });
  const setSettings = (change: Partial<Snapshot['settings']>) =>
    update({ settings: { ...snapshot.settings, ...change } });
  const editLaptop = (id: string | null, change: Partial<Pick<Laptop, 'name' | 'flavour'>>) => {
    if (id === null) {
      update({ thisLaptop: { ...snapshot.thisLaptop, ...change } });
      return;
    }
    update({
      laptops: snapshot.laptops.map((laptop) =>
        laptop.id === id ? { ...laptop, ...change } : laptop,
      ),
    });
  };
  const pair = (id: string, name: string) => {
    const laptop: Laptop = { id, name, flavour: 'paprika', connection: 'connected' };
    const others = snapshot.laptops.filter((existing) => existing.id !== id);
    update({
      laptops: [...others, laptop],
      pairing: { nearby: [], code: null, completed: id },
    });
  };

  return {
    getSnapshot: () => snapshot,
    subscribe: (listener) => listen(listeners, listener),
    onPanelShown: (listener) => listen(shown, listener),
    onPanelHidden: (listener) => listen(hidden, listener),

    readClip(id, maxChars) {
      const text = clips.find((clip) => clip.id === id)?.text ?? '';
      return Promise.resolve({ text: text.slice(0, maxChars), totalChars: text.length });
    },
    pasteClip: () => Promise.resolve(pasteOutcome),
    copyClip: () => Promise.resolve(),
    removeClip(id) {
      const index = clips.findIndex((clip) => clip.id === id);
      const clip = clips[index];
      if (!clip) return;
      removed = { clip, index };
      setClips(clips.filter((other) => other.id !== id));
    },
    undoRemove() {
      if (!removed) return;
      setClips(clips.toSpliced(removed.index, 0, removed.clip));
      removed = null;
    },
    setPaused: (paused) => update({ paused }),
    dismissTooLarge: () => update({ showTooLarge: false }),

    hidePanel: () => emit(hidden),
    openSettings: () => {
      window.open('/settings.html', 'chippy-settings', 'width=600,height=720');
    },
    openSystemSettings: () => undefined,
    installUpdate: () => update({ update: { status: 'idle' } }),
    quit: () => emit(hidden),

    startPairing() {
      triesLeft = MAX_TRIES;
      setPairing({
        code: { text: MOCK_CODE, expiresAt: Date.now() + CODE_LIFETIME, locked: false },
        completed: null,
      });
    },
    stopPairing: () => setPairing({ code: null, completed: null }),
    async joinNearby(laptopId, entered) {
      await wait(300);
      if (triesLeft === 0) return 'locked';
      if (entered !== MOCK_CODE) return --triesLeft === 0 ? 'locked' : 'wrong-code';
      pair(laptopId, snapshot.pairing.nearby.find(({ id }) => id === laptopId)?.name ?? '');
      return 'paired';
    },
    copyInvitation: () => Promise.resolve(),
    async acceptInvitation(invitation) {
      await wait(300);
      if (!invitation.startsWith('chippy-')) return 'invalid';
      pair('invited', 'MacBook');
      return 'paired';
    },

    renameLaptop: (id, name) => editLaptop(id, { name }),
    setFlavour: (id, flavour) => editLaptop(id, { flavour }),
    removeLaptop: (id) =>
      update({ laptops: snapshot.laptops.filter((laptop) => laptop.id !== id) }),
    async setShortcut(shortcut) {
      await wait(100);
      // Stands in for a shortcut that another app has already registered.
      if (shortcut.code === 'KeyT') return 'in-use';
      setSettings({ shortcut });
      return 'saved';
    },
    chooseExcludedApp() {
      const app = { id: 'dashlane', name: 'Dashlane' };
      const others = snapshot.settings.excludedApps.filter(({ id }) => id !== app.id);
      setSettings({ excludedApps: [...others, app] });
      return Promise.resolve();
    },
    removeExcludedApp: (id) =>
      setSettings({
        excludedApps: snapshot.settings.excludedApps.filter((app) => app.id !== id),
      }),
    clearHistory: () => setClips([]),
    setStartAtLogin: (startAtLogin) => setSettings({ startAtLogin }),
    setTheme: (theme) => setSettings({ theme }),
    checkForUpdates() {
      update({ update: { status: 'checking' } });
      void wait(600).then(() => update({ update: { status: 'current' } }));
    },
    copyDiagnostics: () => Promise.resolve(),

    receive(kind, text, from = 'there') {
      const clip = mockClip(kind, text, from, 0);
      setClips([clip, ...clips.filter((other) => other.text !== text)]);
    },
    setConnection: (connection) =>
      update({ laptops: snapshot.laptops.map((laptop) => ({ ...laptop, connection })) }),
    update,
    showPanel: () => emit(shown),
  };
}
