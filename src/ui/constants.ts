/** Layers of per-key settings and lighting. The last one is the Fn layer. */
export const LAYERS = 6;

/** Layers that have SOCD pairs (`SOCD_LAYERS` in crates/hm80-core): the first three. */
export const SOCD_LAYERS = 3;

export const BACKLIGHT_EFFECTS = [
  'Off', 'Custom', 'Static', 'Breathe', 'Cycle', 'Cycle left/right', 'Cycle up/down', 'Cycle out/in',
  'Rainbow moving', 'Pinwheel', 'Spiral', 'Rainbow beacon', 'Reactive simple', 'Reactive wide',
  'Reactive nexus', 'Splash',
] as const;

export const LIGHTBAR_EFFECTS = [
  'Off', 'Static', 'Breathe', 'Cycle', 'Cycle left', 'Cycle right', 'Gravity pendulum', 'Key depth',
] as const;

/** Quick sets of the official app: initial actuation / actuation / reset, in 0.01 mm. */
export const ACTUATION_PRESETS = [
  { name: 'Extreme', init: 10, press: 2, release: 4 },
  { name: 'Fast', init: 0, press: 20, release: 20 },
  { name: 'Normal', init: 0, press: 200, release: 200 },
] as const;

/** The keyboard's screen in pixels (`SCREEN_WIDTH`, `SCREEN_HEIGHT` in crates/hm80-core). */
export const SCREEN_WIDTH = 240;
export const SCREEN_HEIGHT = 135;
/** The most frames a GIF can have (`SCREEN_MAX_FRAMES` in crates/hm80-core, `protocol.py:280`). */
export const SCREEN_MAX_FRAMES = 120;
