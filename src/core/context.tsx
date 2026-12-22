import { createContext, use, useSyncExternalStore, type ReactNode } from 'react';
import type { Core, PairingCore, PairingState, PanelCore, PanelState, Snapshot } from './types';

const CoreContext = createContext<Core | null>(null);
const PanelContext = createContext<PanelCore | null>(null);
const PairingContext = createContext<PairingCore | null>(null);

/** For a window that uses the whole core. */
export function CoreProvider({ core, children }: { core: Core; children: ReactNode }) {
  return (
    <CoreContext value={core}>
      <PanelProvider core={core}>{children}</PanelProvider>
    </CoreContext>
  );
}

/** For the panel. */
export function PanelProvider({ core, children }: { core: PanelCore; children: ReactNode }) {
  return (
    <PanelContext value={core}>
      <PairingProvider core={core}>{children}</PairingProvider>
    </PanelContext>
  );
}

/** For a window that only pairs. */
export function PairingProvider(props: { core: PairingCore; children: ReactNode }) {
  return <PairingContext value={props.core}>{props.children}</PairingContext>;
}

export function useCore(): Core {
  const core = use(CoreContext);
  if (!core) throw new Error('useCore needs a CoreProvider above it');
  return core;
}

export function useSnapshot(): Snapshot {
  const core = useCore();
  return useSyncExternalStore(core.subscribe, core.getSnapshot);
}

export function usePanelCore(): PanelCore {
  const core = use(PanelContext);
  if (!core) throw new Error('usePanelCore needs a provider above it');
  return core;
}

export function usePanelState(): PanelState {
  const core = usePanelCore();
  return useSyncExternalStore(core.subscribe, core.getSnapshot);
}

export function usePairingCore(): PairingCore {
  const core = use(PairingContext);
  if (!core) throw new Error('usePairingCore needs a provider above it');
  return core;
}

export function usePairingState(): PairingState {
  const core = usePairingCore();
  return useSyncExternalStore(core.subscribe, core.getSnapshot);
}
