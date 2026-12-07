const TEXT_INPUTS = new Set(['text', 'number', 'search', 'url', 'tel', 'email', 'password']);
const SWALLOWED = new Set(['Tab', ' ', 'Enter', 'ArrowUp', 'ArrowDown', 'ArrowLeft', 'ArrowRight']);

/** A field where typing is expected. Selects, checkboxes, sliders and buttons are not: keys must not change them. */
export function isTextField(el: { tagName: string; type?: string } | null): boolean {
  if (!el) return false;
  const tag = el.tagName.toUpperCase();
  return tag === 'TEXTAREA' || (tag === 'INPUT' && TEXT_INPUTS.has((el.type ?? 'text').toLowerCase()));
}

/**
 * Desktop window only: it is where people press keys to test them, so a key must not drive the UI (move focus,
 * click the button that kept focus, nudge a slider). Tab is swallowed everywhere; Space, Enter and the arrows
 * everywhere except in text fields. Capture phase and stopPropagation, so the drawn keys' own handlers are
 * silenced too; Space/Enter also on keyup, which is when a focused button clicks. The live key travel comes from
 * the serial protocol, not from DOM key events, so none of this touches it.
 */
export function installKeyGuard(): void {
  const guard = (e: KeyboardEvent): void => {
    if (!SWALLOWED.has(e.key)) return;
    if (e.key !== 'Tab' && isTextField(e.target as Element | null)) return;
    e.preventDefault();
    e.stopPropagation();
  };
  addEventListener('keydown', guard, true);
  addEventListener('keyup', guard, true);
}
