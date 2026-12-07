import { describe, expect, it } from 'vitest';
import { isTextField } from '../src/session/keyGuard';

describe('isTextField', () => {
  it('accepts text-like fields only', () => {
    expect(isTextField({ tagName: 'INPUT', type: 'text' })).toBe(true);
    expect(isTextField({ tagName: 'INPUT', type: 'number' })).toBe(true);
    expect(isTextField({ tagName: 'TEXTAREA' })).toBe(true);
    for (const type of ['range', 'checkbox', 'color', 'file']) expect(isTextField({ tagName: 'INPUT', type })).toBe(false);
    expect(isTextField({ tagName: 'SELECT' })).toBe(false);
    expect(isTextField({ tagName: 'BUTTON' })).toBe(false);
    expect(isTextField(null)).toBe(false);
  });
});
