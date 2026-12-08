/** A distance stored in 0.01 mm, as millimetres with two decimals. */
export const mm = (hundredths: number): string => (hundredths / 100).toFixed(2);

export const formatVersion = (v: readonly number[]): string => v.join('.');

export const sameAction = (a: readonly number[], b: readonly number[]): boolean => a.every((byte, i) => byte === b[i]);

/** Whether a key sends something other than what it sends out of the box on its layer. */
export const isRemapped = (key: { action: readonly number[]; factory: readonly number[] }): boolean =>
  !sameAction(key.action, key.factory);

/** Whether an action does nothing (code 0xFF). */
export const doesNothing = (action: readonly number[]): boolean => action[1] === 0xff;

/** Actuation settings of a key, in 0.01 mm. */
export interface ActuationValues {
  init: number;
  press: number;
  release: number;
}

/**
 * Why these actuation values cannot be used on a key with the given travel, or null if they can.
 * The limits are the ones the reference implementation enforces (and the core checks again).
 */
export function actuationProblem({ init, press, release }: ActuationValues, travel: number): string | null {
  if (press < 1 || release < 1 || init + press < 10) {
    return 'Actuation and reset must be at least 0.01 mm, and initial + actuation at least 0.10 mm.';
  }
  if (init + press > travel) {
    return `Initial + actuation is ${mm(init + press)} mm, deeper than the key travel (${mm(travel)} mm).`;
  }
  if (release > travel) return `Reset is ${mm(release)} mm, deeper than the key travel (${mm(travel)} mm).`;
  return null;
}

/** Hue stored in one byte (0..255 for 0..360 degrees). */
export const byteToHue = (b: number): number => Math.round((b * 360) / 256) % 360;
export const hueToByte = (h: number): number => Math.round((Math.max(h, 0) * 256) / 360) % 256;

/** HSV with value fixed at 100% (hue in degrees, saturation 0..255) to a #rrggbb string. */
export function hsvToHex(hueDeg: number, sat255: number): string {
  const s = sat255 / 255;
  const f = (n: number) => {
    const k = (n + hueDeg / 60) % 6;
    return Math.round(255 * (1 - s * Math.max(0, Math.min(k, 4 - k, 1))));
  };
  return `#${[f(5), f(3), f(1)].map((v) => v.toString(16).padStart(2, '0')).join('')}`;
}

/** #rrggbb to hue in degrees and saturation 0..255. Value is dropped: the keyboard has its own brightness. */
export function hexToHueSat(hex: string): { hue: number; sat: number } {
  const [r, g, b] = [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16) / 255) as [number, number, number];
  const max = Math.max(r, g, b);
  const d = max - Math.min(r, g, b);
  let hue = 0;
  if (d > 0) {
    if (max === r) hue = ((g - b) / d) % 6;
    else if (max === g) hue = (b - r) / d + 2;
    else hue = (r - g) / d + 4;
    hue = (hue * 60 + 360) % 360;
  }
  return { hue: Math.round(hue), sat: max === 0 ? 0 : Math.round((d / max) * 255) };
}
