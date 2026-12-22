import { expect, it } from 'vitest';
import { readPanelKey } from './keys';

const press = (key: string, code: string, extra: Partial<KeyboardEvent> = {}) =>
  readPanelKey({
    key,
    code,
    ctrlKey: false,
    altKey: false,
    metaKey: false,
    shiftKey: false,
    repeat: false,
    isComposing: false,
    ...extra,
  });

it('reads digits from the physical row, so layouts that need Shift still work', () => {
  expect(press('1', 'Digit1')).toEqual({ type: 'paste-index', index: 0 });
  expect(press('&', 'Digit1')).toEqual({ type: 'paste-index', index: 0 });
  expect(press('6', 'Numpad6')).toEqual({ type: 'paste-index', index: 5 });
  expect(press('7', 'Digit7')).toBeNull();
  // A remote desktop or an on-screen keyboard may not say which physical key it was.
  expect(press('3', '')).toEqual({ type: 'paste-index', index: 2 });
  expect(press('7', '')).toBeNull();
  expect(press('&', '')).toBeNull();
});

it('reads letters on layouts that are not Latin', () => {
  expect(press('c', 'KeyC')).toEqual({ type: 'copy' });
  expect(press('म', 'KeyC')).toEqual({ type: 'copy' });
  expect(press('প', 'KeyP')).toEqual({ type: 'toggle-pause' });
});

it('trusts the letter over the position on Latin layouts such as Dvorak', () => {
  expect(press('c', 'KeyI')).toEqual({ type: 'copy' });
  expect(press('j', 'KeyC')).toBeNull();
});

it('does nothing while the global shortcut is still held', () => {
  expect(press('1', 'Digit1', { ctrlKey: true, altKey: true })).toBeNull();
  expect(press('c', 'KeyC', { ctrlKey: true })).toBeNull();
});

it('does not repeat a paste or a removal while the key is held', () => {
  expect(press('Enter', 'Enter', { repeat: true })).toBeNull();
  expect(press('Delete', 'Delete', { repeat: true })).toBeNull();
  expect(press('ArrowDown', 'ArrowDown', { repeat: true })).toEqual({ type: 'move', by: 1 });
});

it('undoes with Ctrl+Z or Cmd+Z only', () => {
  expect(press('z', 'KeyZ', { ctrlKey: true })).toEqual({ type: 'undo' });
  expect(press('z', 'KeyZ', { metaKey: true })).toEqual({ type: 'undo' });
  expect(press('z', 'KeyZ', { ctrlKey: true, altKey: true })).toBeNull();
  expect(press('z', 'KeyZ')).toBeNull();
});
