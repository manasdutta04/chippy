export type PanelKey =
  | { readonly type: 'move'; readonly by: 1 | -1 }
  | { readonly type: 'paste-selected' }
  | { readonly type: 'paste-index'; readonly index: number }
  | { readonly type: 'copy' }
  | { readonly type: 'preview' }
  | { readonly type: 'remove' }
  | { readonly type: 'undo' }
  | { readonly type: 'toggle-pause' }
  | { readonly type: 'close' };

type KeyInput = Pick<
  KeyboardEvent,
  'key' | 'code' | 'ctrlKey' | 'altKey' | 'metaKey' | 'shiftKey' | 'repeat' | 'isComposing'
>;

/**
 * The Latin letter for a key press. Layouts such as Hindi or Greek report their own
 * letters, so those fall back to the physical key.
 */
function latinLetter({ key, code }: KeyInput): string {
  return /^[a-z]$/i.test(key) ? key.toLowerCase() : code.replace(/^Key/, '').toLowerCase();
}

/** Turns a key press into a panel action, or null when the panel has no use for it. */
export function readPanelKey(event: KeyInput): PanelKey | null {
  if (event.isComposing) return null;

  if (event.ctrlKey || event.metaKey || event.altKey) {
    const undo = !event.altKey && !event.shiftKey && latinLetter(event) === 'z';
    return undo && !event.repeat ? { type: 'undo' } : null;
  }

  // Moving is the only thing worth repeating while a key is held.
  if (event.key === 'ArrowDown') return { type: 'move', by: 1 };
  if (event.key === 'ArrowUp') return { type: 'move', by: -1 };
  // A held Space keeps reporting itself. Swallow the repeats so nothing scrolls or clicks.
  if (event.key === ' ') return { type: 'preview' };
  if (event.repeat) return null;

  switch (event.key) {
    case 'Enter':
      return { type: 'paste-selected' };
    case 'Delete':
    case 'Backspace':
      return { type: 'remove' };
    case 'Escape':
      return { type: 'close' };
  }

  // The physical digit row, because some layouts need Shift to type a digit. Remote desktops
  // and on-screen keyboards may not say which physical key it was, and then the digit counts.
  const digit = /^(?:Digit|Numpad)([1-6])$/.exec(event.code || `Digit${event.key}`)?.[1];
  if (digit) return { type: 'paste-index', index: Number(digit) - 1 };

  switch (latinLetter(event)) {
    case 'c':
      return { type: 'copy' };
    case 'p':
      return { type: 'toggle-pause' };
    default:
      return null;
  }
}
