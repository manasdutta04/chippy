import { StrictMode, type ReactNode } from 'react';
import { createRoot } from 'react-dom/client';
import './styles/tokens.css';
import './styles/base.css';
import './ui/ui.css';

/** Draws one window. */
export function draw(content: ReactNode) {
  const root = document.getElementById('root');
  if (!root) throw new Error('This page has no #root element');
  createRoot(root).render(<StrictMode>{content}</StrictMode>);
}

/** Right click would offer Refresh and Print. Text fields keep Paste. */
export function leaveOutTheBrowserMenu() {
  document.addEventListener('contextmenu', (event) => {
    if (!(event.target instanceof HTMLInputElement)) event.preventDefault();
  });
}
