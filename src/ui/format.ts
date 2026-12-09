import type { CalibrationView, ModeInfo, Modes } from '../session/session';

/** A distance stored in 0.01 mm, as millimetres with two decimals. */
export const mm = (hundredths: number): string => (hundredths / 100).toFixed(2);

export const formatVersion = (v: readonly number[]): string => v.join('.');

export const sameAction = (a: readonly number[], b: readonly number[]): boolean => a.every((byte, i) => byte === b[i]);

/** Whether a key sends something other than what it sends out of the box on its layer. */
export const isRemapped = (key: { action: readonly number[]; factory: readonly number[] }): boolean =>
  !sameAction(key.action, key.factory);

/** Whether an action does nothing (code 0xFF). */
export const doesNothing = (action: readonly number[]): boolean => action[1] === 0xff;

/**
 * Why a key mode other than Press cannot be applied with these values, or null if it can: every action the mode
 * sends chosen, count and time within the core's ranges where the mode uses them. The core checks again.
 */
export function modeProblem(
  spec: ModeInfo,
  slots: readonly (readonly number[] | null)[],
  count: number,
  time: number,
  ranges: Pick<Modes, 'count' | 'time'>,
): string | null {
  for (const [i, name] of [spec.action, spec.action2].entries()) {
    const action = slots[i];
    if (name && (!action || doesNothing(action))) return `Choose an action for “${name}”.`;
  }
  const outside = (v: number, [min, max]: readonly [number, number]) => !Number.isInteger(v) || v < min || v > max;
  if (spec.count && outside(count, ranges.count)) return `${spec.count} must be ${ranges.count[0]}–${ranges.count[1]}.`;
  if (spec.time && outside(time, ranges.time)) return `${spec.time} must be ${ranges.time[0]}–${ranges.time[1]} ms.`;
  return null;
}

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

export type CalibrationKind = 'ok' | 'failed' | 'never' | 'unknown' | 'none' | 'measured' | 'waiting';

/**
 * How a key's calibration reads: status 2 ok, 1 failed, 0 never; `none` where the key has not reported. While
 * calibrating, only this run counts: `measured` (ok), `failed`, or `waiting` for a key not measured yet.
 */
export const calibrationKind = (entry: CalibrationView | null | undefined, calibrating = false): CalibrationKind => {
  if (calibrating) return !entry?.measured ? 'waiting' : entry.status === 2 ? 'measured' : 'failed';
  return !entry ? 'none' : entry.status === 2 ? 'ok' : entry.status === 1 ? 'failed' : entry.status === 0 ? 'never' : 'unknown';
};

/**
 * The size an image is sent at: unchanged if it fits the screen, else scaled down keeping its aspect ratio, the way
 * the reference does it with Qt's `QSize::scaled(240, 135, KeepAspectRatio)` (`gui.py:117-119`), never below 1 pixel.
 */
export function fitScreen(width: number, height: number, screenW: number, screenH: number): [number, number] {
  if (width <= screenW && height <= screenH) return [width, height];
  const byHeight = Math.floor((screenH * width) / height);
  return byHeight <= screenW
    ? [Math.max(1, byHeight), screenH]
    : [screenW, Math.max(1, Math.floor((screenW * height) / width))];
}

const pad256 = (n: number): number => Math.ceil(n / 256) * 256;

/**
 * The file the keyboard stores and the size announced before it, the way the reference computes them
 * (`protocol.py:287-292`, `gui.py:137-138`): 41 header bytes, then 2 bytes a pixel (3 with PNG alpha), padded to
 * 256; the announce counts 3 bytes a pixel for GIF and PNG, so for a GIF it is more than the file.
 */
export function screenSizes(width: number, height: number, frames: number, ext: string): { file: number; announced: number } {
  const pixels = width * height * frames;
  const announcedPerPixel = ext === 'gif' || ext === 'png' ? 3 : 2;
  return {
    file: pad256(41 + pixels * (ext === 'png' ? 3 : 2)),
    announced: pad256(41 + pixels * announcedPerPixel),
  };
}

/**
 * The reference's own upload estimate in seconds (`gui.py:1479-1481`): the keyboard erases about 0.9 MB of the
 * announced size a second (plus 1 s), then pulls about 15 KB a second. An estimate, not a measurement.
 */
export const uploadEstimate = (sizes: { file: number; announced: number }): { erase: number; transfer: number } => ({
  erase: 1 + sizes.announced / 900_000,
  transfer: sizes.file / 15_000,
});

/** Seconds as "45 s" or "3 min 20 s". */
export function formatDuration(secs: number): string {
  const s = Math.max(0, Math.round(secs));
  return s < 60 ? `${s} s` : `${Math.floor(s / 60)} min${s % 60 ? ` ${s % 60} s` : ''}`;
}

/** The upload's timing line: "Elapsed 1 min 5 s · the keyboard asked for data 2 s ago", each part when known. */
export function uploadTiming(elapsedSecs: number | null, idleSecs: number | null): string {
  const parts = [];
  if (elapsedSecs !== null) parts.push(`Elapsed ${formatDuration(elapsedSecs)}`);
  if (idleSecs !== null) parts.push(`${parts.length ? 'the' : 'The'} keyboard asked for data ${idleSecs < 1 ? 'just now' : `${formatDuration(idleSecs)} ago`}`);
  return parts.join(' · ');
}
