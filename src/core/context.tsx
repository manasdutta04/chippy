import { createContext, use, useSyncExternalStore, type ReactNode } from 'react';
import type {
  Core,
  PairingCore,
  PairingState,
  PanelCore,
  PanelState,
  SettingsCore,
  SettingsState,
} from './types';

const PanelContext = createContext<PanelCore | null>(null);
const PairingContext = createContext<PairingCore | null>(null);
const SettingsContext = createContext<SettingsCore | null>(null);

/** For a page that shows more than one window's content, which only the gallery does. */
export function CoreProvider({ core, children }: { core: Core; children: ReactNode }) {
  return (
    <PanelProvider core={core}>
      <PairingProvider core={core}>
        <SettingsProvider core={core}>{children}</SettingsProvider>
      </PairingProvider>
    </PanelProvider>
  );
}

export function PanelProvider(props: { core: PanelCore; children: ReactNode }) {
  return <PanelContext value={props.core}>{props.children}</PanelContext>;
}

export function PairingProvider(props: { core: PairingCore; children: ReactNode }) {
  return <PairingContext value={props.core}>{props.children}</PairingContext>;
}

export function SettingsProvider(props: { core: SettingsCore; children: ReactNode }) {
  return <SettingsContext value={props.core}>{props.children}</SettingsContext>;
}

function found<T>(core: T | null, window: string): T {
  if (!core) throw new Error(`This needs the core for the ${window} above it`);
  return core;
}

export const usePanelCore = (): PanelCore => found(use(PanelContext), 'panel');
export const usePairingCore = (): PairingCore => found(use(PairingContext), 'pairing window');
export const useSettingsCore = (): SettingsCore =>
  found(use(SettingsContext), 'settings window');

export function usePanelState(): PanelState {
  const core = usePanelCore();
  return useSyncExternalStore(core.subscribe, core.getSnapshot);
}

export function usePairingState(): PairingState {
  const core = usePairingCore();
  return useSyncExternalStore(core.subscribe, core.getSnapshot);
}

export function useSettingsState(): SettingsState {
  const core = useSettingsCore();
  return useSyncExternalStore(core.subscribe, core.getSnapshot);
}
