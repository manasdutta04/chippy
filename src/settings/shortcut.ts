import type { Modifier, Shortcut } from '../core/types';

type KeyInput = Pick<KeyboardEvent, 'code' | 'ctrlKey' | 'altKey' | 'shiftKey' | 'metaKey'>;

const modifierCode = /^(?:Control|Alt|Shift|Meta|OS)(?:Left|Right)?$/;
/** Keys that make sense in a global shortcut. */
const usableCode = /^(?:Key[A-Z]|Digit\d|F\d{1,2}|Arrow(?:Up|Down|Left|Right)|Space|Insert)$/;

export type ShortcutReading =
  | { readonly status: 'incomplete' }
  | { readonly status: 'unusable' }
  | { readonly status: 'ready'; readonly shortcut: Shortcut };

/** Reads a key press as a global shortcut. It needs Ctrl, Alt or Command to not block typing. */
export function readShortcut(event: KeyInput): ShortcutReading {
  if (modifierCode.test(event.code)) return { status: 'incomplete' };
  if (!usableCode.test(event.code)) return { status: 'unusable' };
  if (!event.ctrlKey && !event.altKey && !event.metaKey) return { status: 'unusable' };

  const modifiers: Modifier[] = [];
  if (event.ctrlKey) modifiers.push('ctrl');
  if (event.altKey) modifiers.push('alt');
  if (event.shiftKey) modifiers.push('shift');
  if (event.metaKey) modifiers.push('meta');
  return { status: 'ready', shortcut: { modifiers, code: event.code } };
}
