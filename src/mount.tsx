import { StrictMode, type ReactNode } from 'react';
import { createRoot } from 'react-dom/client';
import { CoreProvider } from './core/context';
import { loadCore } from './core/load';
import { followTheme } from './core/theme';
import './styles/tokens.css';
import './styles/base.css';
import './ui/ui.css';

/** Draws one window. */
export function draw(content: ReactNode) {
  const root = document.getElementById('root');
  if (!root) throw new Error('This page has no #root element');
  createRoot(root).render(<StrictMode>{content}</StrictMode>);
}

/** Starts a window that uses the whole core: connect, set the theme, then draw. */
export async function mount(content: ReactNode) {
  const core = await loadCore();
  followTheme(() => core.getSnapshot().settings.theme, core.subscribe);
  draw(<CoreProvider core={core}>{content}</CoreProvider>);
}
