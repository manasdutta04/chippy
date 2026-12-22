import { createContext, use, useSyncExternalStore, type ReactNode } from 'react';
import type { Core, PairingCore, PairingState, Snapshot } from './types';

const CoreContext = createContext<Core | null>(null);
const PairingContext = createContext<PairingCore | null>(null);

export function CoreProvider({ core, children }: { core: Core; children: ReactNode }) {
  return (
    <CoreContext value={core}>
      <PairingProvider core={core}>{children}</PairingProvider>
    </CoreContext>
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

export function usePairingCore(): PairingCore {
  const core = use(PairingContext);
  if (!core) throw new Error('usePairingCore needs a provider above it');
  return core;
}

export function usePairingState(): PairingState {
  const core = usePairingCore();
  return useSyncExternalStore(core.subscribe, core.getSnapshot);
}
