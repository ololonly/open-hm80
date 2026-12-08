import { describe, expect, it } from 'vitest';
import { actuationProblem, doesNothing, isRemapped } from '../src/ui/format';

describe('actuationProblem', () => {
  it('applies the reference limits', () => {
    expect(actuationProblem({ init: 0, press: 200, release: 200 }, 330)).toBeNull();
    expect(actuationProblem({ init: 10, press: 2, release: 4 }, 330)).toBeNull();
    expect(actuationProblem({ init: 0, press: 5, release: 5 }, 330)).toMatch(/at least/);
    expect(actuationProblem({ init: 200, press: 200, release: 10 }, 330)).toMatch(/deeper/);
    expect(actuationProblem({ init: 0, press: 100, release: 400 }, 330)).toMatch(/Reset/);
  });
});

describe('key assignments', () => {
  it('tells a remapped key from its default', () => {
    expect(isRemapped({ action: [0, 0x45, 0xff], factory: [0, 0x45, 0xff] })).toBe(false);
    expect(isRemapped({ action: [2, 2, 0xff], factory: [0, 0x45, 0xff] })).toBe(true);
    expect(doesNothing([0, 0xff, 0xff])).toBe(true);
    expect(doesNothing([0, 0x04, 0xff])).toBe(false);
  });
});
