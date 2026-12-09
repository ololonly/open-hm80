import type { Attention, SessionState } from '../session/session';
import { formatVersion } from './format';

/** The pill's colour: teal syncing, amber listening or stopped, grey offline, blue while a run holds the window. */
export type Tone = 'sync' | 'listen' | 'off' | 'run';

export interface HeaderStatus {
  tone: Tone;
  pill: string;
  detail: string;
}

/** One line on why the app only listens; the pairing panel below the header says it in full. */
const REASON: Record<Attention['kind'], string> = {
  'not-paired': 'Not paired yet: confirm a profile to start syncing',
  'firmware-changed': 'Firmware changed since pairing: confirm again',
  'profile-missing': 'No stored profile: import one',
  'profile-corrupt': 'The stored profile cannot be read: import one',
  'profile-changed': 'The profile file changed outside the app: confirm again',
  'broken-firmware': 'This firmware build is reported broken: the app will not pair with it',
  halted: 'Stopped answering for this connection: unplug and plug in again',
};

export const uploadRunning = (state: Pick<SessionState, 'screenUpload'>): boolean =>
  state.screenUpload?.state === 'waiting' || state.screenUpload?.state === 'sending';

/** Whole percent of the file sent. */
export const uploadPercent = (upload: { sent: number; total: number }): number =>
  upload.total > 0 ? Math.floor((upload.sent * 100) / upload.total) : 0;

interface RunView {
  calibrating: boolean;
  /** The core's phase, `busy` included. */
  phase: string;
}

/**
 * Whether a calibration run was lost: it was on and the keyboard disconnected, which makes the keyboard discard it
 * (Stop, closing the window and Quit save it instead). The snapshot does not say so; the window derives it from
 * two snapshots in a row. Cleared by the next run or the next connection.
 */
export function calibrationLost(prev: RunView, next: RunView, lost: boolean): boolean {
  const offline = (phase: string) => phase === 'disconnected' || phase === 'busy';
  if (next.calibrating) return false;
  if (prev.calibrating) return offline(next.phase);
  return lost && !(offline(prev.phase) && !offline(next.phase));
}

/** The header's status pill and the line next to it, for every state the snapshot can be in. */
export function headerStatus(state: SessionState): HeaderStatus {
  const firmware = state.firmware
    ? `Firmware ${formatVersion(state.firmware)} ${state.firmwareBroken ? 'reported broken' : state.firmwareKnown ? 'verified' : 'not verified'}`
    : null;
  const join = (...parts: (string | null)[]) => parts.filter(Boolean).join(' · ');

  if (state.halt === 'firmware-request' || (state.phase === 'disconnected' && state.firmwareRequestSeenAt !== null)) {
    return { tone: 'listen', pill: 'Wants firmware', detail: 'The keyboard asks for a firmware image. The app never sends firmware and stopped answering' };
  }
  if (state.halt === 'identity-changed') {
    return { tone: 'listen', pill: 'Stopped', detail: 'The keyboard reported another model or firmware mid-session. Unplug it and plug it in again' };
  }
  if (state.calibrating) {
    return { tone: 'run', pill: 'Calibrating', detail: 'Press each key slowly to the bottom, then Stop and save. Other sections are locked' };
  }
  if (uploadRunning(state)) {
    return {
      tone: 'run',
      pill: 'Uploading image',
      detail: `Screen image ${uploadPercent(state.screenUpload!)}%. Other sections are locked until it ends`,
    };
  }
  switch (state.phase) {
    case 'disconnected':
      return state.busy
        ? { tone: 'listen', pill: 'Port busy', detail: state.error ?? 'Another program holds the port. Close HM Driver, tray icon included' }
        : { tone: 'off', pill: 'Not connected', detail: state.error ?? 'Waiting for the keyboard. The app finds it by itself' };
    case 'listening':
      return {
        tone: 'listen',
        pill: 'Listening only',
        detail: join(firmware, state.attention ? REASON[state.attention.kind] : 'Waiting for a few consistent heartbeats'),
      };
    case 'active':
      return {
        tone: 'sync',
        pill: 'Syncing',
        detail: join(
          firmware,
          state.pulled === 0 ? 'The keyboard already matched the profile' : `The keyboard took ${state.pulled} key record${state.pulled === 1 ? '' : 's'}`,
        ),
      };
  }
}

/** Why settings cannot be changed now, and whether the pairing panel is the way out. */
export interface EditBlock {
  text: string;
  pairing: boolean;
}

/**
 * Why the core would refuse every settings edit now (`Core::edit` in src-tauri/src/sync.rs), or null while it syncs.
 * Calibration and screen uploads lock the window on their own section, so they are not repeated here.
 */
export function editBlock(state: Pick<SessionState, 'phase' | 'attention' | 'pendingImport'>): EditBlock | null {
  if (state.pendingImport !== null) return { text: 'Confirm or discard the imported profile first.', pairing: true };
  switch (state.phase) {
    case 'active':
      return null;
    case 'disconnected':
      return { text: 'Changes need syncing. The keyboard is not connected.', pairing: false };
    case 'listening':
      return state.attention
        ? {
            text: `Changes need syncing. ${REASON[state.attention.kind]}.`,
            // Broken firmware and a halt have no way out in the window.
            pairing: state.attention.kind !== 'halted' && state.attention.kind !== 'broken-firmware',
          }
        : { text: 'Changes need syncing. The app is waiting for a few consistent heartbeats.', pairing: false };
  }
}

/** What the layer bar says next to its tabs. `warn` is amber; `active` puts the teal dot in front. */
export interface LayerNote {
  text: string;
  warn?: boolean;
  active?: boolean;
}

/**
 * The note next to the layer bar. A tab shows its layer and, while syncing and not locked, switches the keyboard to
 * it; the Fn layer only shows.
 */
export function layerNote(
  state: Pick<SessionState, 'phase' | 'activeLayer' | 'liveSettings'>,
  shown: number,
  fnLayer: number,
  locked: boolean,
  name: (layer: number) => string,
): LayerNote | null {
  if (shown === fnLayer) return { text: 'Fn works while Fn is held: view and edit only' };
  if (state.phase === 'disconnected') return { text: 'Not connected: tabs only show a layer' };
  const active = state.activeLayer;
  if (active === null) return { text: 'Not syncing: tabs only show a layer' };
  if (active === shown) return { text: 'Active on the keyboard', active: true };
  if (!state.liveSettings) return { text: `Keyboard stays on ${name(active)}: switching needs syncing`, warn: true };
  if (locked) return { text: `Keyboard stays on ${name(active)} until the run ends`, warn: true };
  return null;
}
