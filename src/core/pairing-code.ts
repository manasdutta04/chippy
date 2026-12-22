export const CODE_LENGTH = 7;
/** Shown as two groups, which are easier to read across a desk. */
export const CODE_SPLIT = 3;

/**
 * What a code is made of. 0, 1, I, L and O are left out, because they are easy to mistake for
 * each other. A code always has at least one letter and one digit.
 */
const NOT_IN_A_CODE = /[^2-9A-HJKMNP-Z]/g;

/** Turns whatever was typed or pasted into a code, or as much of one as there is. */
export function cleanCode(text: string): string {
  return text.toUpperCase().replace(NOT_IN_A_CODE, '').slice(0, CODE_LENGTH);
}
