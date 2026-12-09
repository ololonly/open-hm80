import type { KeyRecord, ScreenUpload, SessionState } from '../session/session';
import { calibrationCounts } from './board';
import { BACKLIGHT_EFFECTS, LIGHTBAR_EFFECTS, SOCD_LAYERS } from './constants';
import { mm } from './format';
import type { Section } from './Header';
import { KEYS } from './layout';
import { uploadPercent } from './status';

/** What one key does now, in words. */
export function keySentence(k: KeyRecord): string {
  switch (k.mode) {
    case 0:
      return `Sends ${k.label}.`;
    case 1:
      return `Sends ${k.label}, and ${k.label2} when let go.`;
    case 2:
      return `Taps send ${k.label}, holding sends ${k.label2}.`;
    case 3:
      return `Each press taps ${k.label} ${k.count} times, every ${k.time} ms.`;
    case 4:
      return `While held, taps ${k.label} every ${k.time} ms.`;
    case 6:
      return `Slow presses send ${k.label}, fast ones ${k.label2}.`;
    default:
      return `Sends ${k.label}, in a mode the app cannot edit.`;
  }
}

const actuationSentence = (k: KeyRecord): string =>
  `${k.init ? `Initial ${mm(k.init)} mm, actuation` : 'Actuation'} ${mm(k.press)} mm, reset ${mm(k.release)} mm.`;

/** The one sentence the selected keys share, or `differ` when they do not. */
function shared(keys: readonly KeyRecord[], sentence: (k: KeyRecord) => string, differ: string): string {
  const all = new Set(keys.map(sentence));
  return all.size === 1 ? [...all][0]! : differ;
}

const SELECT = 'Select keys on the board. Shift-click adds keys.';

/**
 * The inspector's second header line: what the selection does now, in words. `keys` are the records of the selected
 * keys on the layer shown, `lighting` that layer's struct as the keyboard reported it. Empty where the panel says it.
 */
export function inspectorLine(
  section: Section,
  layer: number,
  keys: readonly KeyRecord[],
  lighting: Uint8Array | null,
): string {
  switch (section) {
    case 'keys': {
      if (!keys.length) return SELECT;
      if (new Set(keys.map((k) => k.mode)).size > 1) return 'These keys have different modes.';
      return shared(keys, keySentence, keys[0]!.mode === 0 ? 'These keys send different actions.' : 'These keys have different settings.');
    }
    case 'actuation':
      return keys.length ? shared(keys, actuationSentence, 'These keys have different actuation.') : SELECT;
    case 'socd':
      return layer < SOCD_LAYERS
        ? 'While both keys of a pair are held, the one pressed last wins. Release it and the other one comes back.'
        : `SOCD pairs work on layers 1–${SOCD_LAYERS} only.`;
    case 'lighting':
      return lighting
        ? `${BACKLIGHT_EFFECTS[lighting[0]! & 0x0f]} backlight, light bar ${LIGHTBAR_EFFECTS[(lighting[0]! >> 4) & 7]!.toLowerCase()}.`
        : 'Lighting is read from the keyboard while it syncs.';
    default:
      return '';
  }
}

/** The inspector line on Calibration: this run's counts while it runs, else how much of the table is calibrated. */
export function calibrationLine(state: Pick<SessionState, 'phase' | 'calibration' | 'calibrating'>): string {
  if (state.calibrating) {
    const n = calibrationCounts(state.calibration, true);
    return `Calibrating: ${n.measured} done, ${n.failed} failed.`;
  }
  if (state.phase === 'disconnected') return 'Not connected.';
  if (!state.calibration.some(Boolean)) return 'Waiting for the keyboard…';
  const n = calibrationCounts(state.calibration, false);
  return `${n.ok} of ${KEYS.length} keys calibrated${n.failed ? `, ${n.failed} with an error` : ''}.`;
}

/** The inspector line on Screen: the upload while it runs, else the image chosen. */
export function screenLine(upload: ScreenUpload | null, image: { name: string; frames: number } | null): string {
  if (upload?.state === 'waiting') return 'Uploading: the keyboard is erasing its stored image.';
  if (upload?.state === 'sending') return `Uploading ${uploadPercent(upload)}%.`;
  if (!image) return 'No image chosen.';
  return `Ready to upload: ${image.name}, ${image.frames > 1 ? `${image.frames} frames` : 'a still image'}.`;
}
