import { StrictMode, type ReactNode } from 'react';
import { createRoot } from 'react-dom/client';
import { CoreProvider } from './core/context';
import { loadCore } from './core/load';
import { followTheme } from './core/theme';
import './styles/tokens.css';
import './styles/base.css';
import './ui/ui.css';

/** Starts one window: connect to the core, set the theme, then draw. */
export async function mount(content: ReactNode) {
  const root = document.getElementById('root');
  if (!root) throw new Error('This page has no #root element');
  const core = await loadCore();
  followTheme(core);
  createRoot(root).render(
    <StrictMode>
      <CoreProvider core={core}>{content}</CoreProvider>
    </StrictMode>,
  );
}
