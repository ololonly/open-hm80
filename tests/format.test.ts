import { describe, expect, it } from 'vitest';
import { actuationProblem } from '../src/ui/format';

describe('actuationProblem', () => {
  it('applies the reference limits', () => {
    expect(actuationProblem({ init: 0, press: 200, release: 200 }, 330)).toBeNull();
    expect(actuationProblem({ init: 10, press: 2, release: 4 }, 330)).toBeNull();
    expect(actuationProblem({ init: 0, press: 5, release: 5 }, 330)).toMatch(/at least/);
    expect(actuationProblem({ init: 200, press: 200, release: 10 }, 330)).toMatch(/deeper/);
    expect(actuationProblem({ init: 0, press: 100, release: 400 }, 330)).toMatch(/Reset/);
  });
});
