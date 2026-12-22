import type { Core, ThemePreference } from './types';

/** Keeps `data-theme` on the document in step with the setting and, for "system", the OS. */
export function followTheme(core: Core, root: HTMLElement = document.documentElement) {
  const systemDark = window.matchMedia('(prefers-color-scheme: dark)');
  const resolve = (theme: ThemePreference) => {
    if (theme !== 'system') return theme;
    return systemDark.matches ? 'dark' : 'light';
  };
  const apply = () => {
    root.dataset.theme = resolve(core.getSnapshot().settings.theme);
  };
  apply();
  systemDark.addEventListener('change', apply);
  const unsubscribe = core.subscribe(apply);
  return () => {
    systemDark.removeEventListener('change', apply);
    unsubscribe();
  };
}
