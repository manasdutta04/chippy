import { createContext, use, useSyncExternalStore, type ReactNode } from 'react';
import type { Core, Snapshot } from './types';

const CoreContext = createContext<Core | null>(null);

export function CoreProvider({ core, children }: { core: Core; children: ReactNode }) {
  return <CoreContext value={core}>{children}</CoreContext>;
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
