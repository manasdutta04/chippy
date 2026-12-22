import { expect, it } from 'vitest';
import { readShortcut } from './shortcut';

const press = (code: string, modifiers: Partial<KeyboardEvent> = {}) =>
  readShortcut({
    code,
    ctrlKey: false,
    altKey: false,
    shiftKey: false,
    metaKey: false,
    ...modifiers,
  });

it('waits while only modifiers are down', () => {
  expect(press('ControlLeft', { ctrlKey: true }).status).toBe('incomplete');
});

it('accepts a modifier and a key', () => {
  expect(press('KeyB', { ctrlKey: true, shiftKey: true })).toEqual({
    status: 'ready',
    shortcut: { modifiers: ['ctrl', 'shift'], code: 'KeyB' },
  });
});

it('refuses shortcuts that would take over ordinary typing', () => {
  expect(press('KeyB').status).toBe('unusable');
  expect(press('KeyB', { shiftKey: true }).status).toBe('unusable');
  expect(press('Enter', { ctrlKey: true }).status).toBe('unusable');
});
