import { expect, it } from 'vitest';
import { MOCK_CODE } from '../dev/mock-core';
import { scenarios } from '../dev/scenarios';
import { CODE_LENGTH, cleanCode } from './pairing-code';

it('accepts a code however it is typed or pasted', () => {
  expect(cleanCode('k7m4qxp')).toBe('K7M4QXP');
  expect(cleanCode(' K7M 4QXP\n')).toBe('K7M4QXP');
  expect(cleanCode('K7M-4QXP and more')).toBe('K7M4QXP');
});

it('ignores characters that are never in a code', () => {
  expect(cleanCode('0O1IL')).toBe('');
  expect(cleanCode('é2₹3अ')).toBe('23');
});

it('uses real codes in development', () => {
  for (const code of [MOCK_CODE, scenarios.pairingCode.pairing.code.text]) {
    expect(cleanCode(code)).toBe(code);
    expect(code).toHaveLength(CODE_LENGTH);
    expect(code).toMatch(/[A-Z]/);
    expect(code).toMatch(/\d/);
  }
});
