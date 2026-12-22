import type { ThemePreference } from './types';

/**
 * Keeps `data-theme` on the document in step with the setting and, for "system", the OS.
 * Leave the arguments out in a window that has no setting to follow.
 */
export function followTheme(
  getTheme: () => ThemePreference = () => 'system',
  subscribe: (listener: () => void) => () => void = () => () => undefined,
  root: HTMLElement = document.documentElement,
) {
  const systemDark = window.matchMedia('(prefers-color-scheme: dark)');
  const resolve = (theme: ThemePreference) => {
    if (theme !== 'system') return theme;
    return systemDark.matches ? 'dark' : 'light';
  };
  const apply = () => {
    root.dataset.theme = resolve(getTheme());
  };
  apply();
  systemDark.addEventListener('change', apply);
  const unsubscribe = subscribe(apply);
  return () => {
    systemDark.removeEventListener('change', apply);
    unsubscribe();
  };
}
