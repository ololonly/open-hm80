import type { Attention, SessionState, UpdateStatus } from '../session/session';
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

/** Why settings cannot be changed now. */
export interface EditBlock {
  text: string;
}

/**
 * Why the core would refuse every settings edit now (`Core::edit` in src-tauri/src/sync.rs), or null while it syncs.
 * Calibration and screen uploads lock the window on their own section, so they are not repeated here.
 */
export function editBlock(state: Pick<SessionState, 'phase' | 'attention' | 'pendingImport'>): EditBlock | null {
  if (state.pendingImport !== null) return { text: 'Confirm or discard the imported profile first.' };
  switch (state.phase) {
    case 'active':
      return null;
    case 'disconnected':
      return { text: 'Changes need syncing. The keyboard is not connected.' };
    case 'listening':
      return state.attention
        ? { text: `Changes need syncing. ${REASON[state.attention.kind]}.` }
        : { text: 'Changes need syncing. The app is waiting for a few consistent heartbeats.' };
  }
}

/** A step of the pairing screen; `blocked` is amber: the app will not go on from here by itself. */
export interface PairingStep {
  status: 'done' | 'current' | 'todo' | 'blocked';
  title: string;
  detail: string;
}

export interface PairingView {
  heading: string;
  lead: string;
  /** Keyboard, profile, confirmation. */
  steps: [PairingStep, PairingStep, PairingStep];
  /** Why the app asks, in full; null where the steps say it all. */
  reason: string | null;
  /** Whether Confirm and sync can be pressed: the cases where `Core::confirm_pairing` may accept it. */
  confirmable: boolean;
}

type PairingInput = Pick<
  SessionState,
  'phase' | 'busy' | 'error' | 'port' | 'firmware' | 'firmwareKnown' | 'attention' | 'pendingImport' | 'profileStatus' | 'pairedFirmware'
>;

/** Reasons the user can resolve by confirming a profile. */
const PAIRABLE: readonly Attention['kind'][] = ['not-paired', 'firmware-changed', 'profile-changed', 'profile-missing', 'profile-corrupt'];

/** What happened, for each reason the app keeps listening. */
function explain(attention: Attention): string {
  switch (attention.kind) {
    case 'not-paired':
      return 'This keyboard has not been paired with a profile yet.';
    case 'firmware-changed':
      return `The keyboard now runs firmware ${formatVersion(attention.current)}. The pairing was confirmed for ${formatVersion(attention.paired)}.`;
    case 'profile-missing':
      return 'There is no stored profile. Import one below: the app never falls back to factory defaults.';
    case 'profile-corrupt':
      return 'The stored profile file cannot be read. Import a profile below; the unreadable file is kept as a backup.';
    case 'profile-changed':
      return 'The stored profile file was changed outside the app since the pairing was confirmed.';
    case 'broken-firmware':
      return 'The keyboard runs a firmware build reported as broken (no key presses, no lighting). The app will not pair with it. Install another version with the official HM Driver.';
    case 'halted':
      return 'The app stopped answering for this connection (see the notice above). Unplug the keyboard and plug it in again to start over.';
  }
}

/**
 * The pairing screen, or null when the window has nothing to ask. It is there while an import waits, while the app
 * listens for a reason the user can act on (a halt alone is the banners' business), and on a first connection while
 * the keyboard is still settling. Confirmable exactly where the pairing panel always allowed it.
 */
export function pairingView(state: PairingInput): PairingView | null {
  const { phase, attention, pendingImport, firmware } = state;
  const firstRun = state.pairedFirmware === null;
  const show =
    pendingImport !== null ||
    (attention !== null && attention.kind !== 'halted') ||
    (phase === 'listening' && firstRun && attention === null);
  if (!show) return null;

  const missing = attention?.kind === 'profile-missing' || attention?.kind === 'profile-corrupt';
  const confirmable =
    firmware !== null &&
    (attention === null
      ? phase === 'active' && pendingImport !== null
      : PAIRABLE.includes(attention.kind) && (pendingImport !== null || !missing));

  const join = (...parts: (string | null)[]) => parts.filter(Boolean).join(' · ');
  const version = firmware ? formatVersion(firmware) : null;
  const keyboard: PairingStep =
    phase === 'disconnected'
      ? {
          status: 'todo',
          title: 'Connect the keyboard',
          detail: state.busy ? state.error ?? 'Another program holds the port' : 'The app finds it by itself',
        }
      : attention?.kind === 'halted'
        ? { status: 'blocked', title: 'Keyboard stopped', detail: 'Unplug it and plug it in again' }
        : attention?.kind === 'broken-firmware'
          ? { status: 'blocked', title: 'Firmware not supported', detail: join(state.port, `firmware ${version} reported broken`) }
          : firmware === null || (phase === 'listening' && attention === null)
            ? { status: 'todo', title: 'Keyboard found', detail: join(state.port, 'waiting for a few consistent heartbeats') }
            : {
                status: 'done',
                title: 'Keyboard found',
                detail: join(state.port, `firmware ${version} ${state.firmwareKnown ? 'verified' : 'not verified'}`),
              };
  const profile: PairingStep =
    pendingImport !== null
      ? { status: 'done', title: 'Profile imported', detail: pendingImport }
      : state.profileStatus === 'ok'
        ? {
            status: 'done',
            title: 'Profile stored',
            detail: attention?.kind === 'profile-changed' ? 'Changed outside the app since the pairing' : "The app's stored profile",
          }
        : {
            status: 'todo',
            title: 'Import a profile',
            detail: state.profileStatus === 'corrupt' ? 'The stored file cannot be read' : 'The .hmc file of HM Driver, or a backup',
          };
  const confirm: PairingStep = {
    status: confirmable ? 'current' : 'todo',
    title: 'Confirm pairing',
    detail: 'Makes this profile the master copy',
  };
  const steps: [PairingStep, PairingStep, PairingStep] = [keyboard, profile, confirm];
  // The first step left to do is the current one, unless something blocks the way.
  const next = steps.find((s) => s.status !== 'done');
  if (next?.status === 'todo') next.status = 'current';

  return {
    heading: firstRun ? 'Set up your HM80' : 'Confirm the pairing again',
    lead:
      phase === 'active'
        ? 'The keyboard keeps syncing with the stored profile until you confirm or discard the import.'
        : 'Until you confirm, the app only listens. Nothing is written to the keyboard.',
    steps,
    reason:
      attention === null
        ? null
        : pendingImport !== null && missing
          ? `The imported file ${pendingImport} is waiting for your confirmation below.`
          : explain(attention),
    confirmable,
  };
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

/** What installing an update does, in one line. */
export const UPDATE_EFFECT =
  'Installing restarts the app in a few seconds. Syncing pauses meanwhile; the keyboard keeps working on the settings it stores.';

/** Why an update cannot be installed now, in the core's words, or null. The core refuses these too. */
export function updateBlock(state: Pick<SessionState, 'pendingImport' | 'calibrating' | 'screenUpload'>): string | null {
  if (state.pendingImport !== null) return 'Confirm or discard the imported profile first.';
  if (state.calibrating) return 'Stop calibration first (Stop and save).';
  if (uploadRunning(state)) return 'Wait for the screen upload to finish, or cancel it.';
  return null;
}

/** One line on where checking for or installing an update stands; null when nothing was checked yet. */
export function updateLine(status: UpdateStatus): { text: string; tone?: 'ok' | 'warn' } | null {
  switch (status.kind) {
    case 'idle':
      return null;
    case 'checking':
      return { text: 'Checking for updates…' };
    case 'up-to-date':
      return { text: `Up to date (${status.version}).`, tone: 'ok' };
    case 'available':
      return { text: `open-hm80 ${status.version} is available.`, tone: 'ok' };
    case 'downloading': {
      const got =
        status.total && status.total > 0
          ? `${uploadPercent({ sent: status.received, total: status.total })}%`
          : `${(status.received / 1048576).toFixed(1)} MB`;
      return { text: `Downloading open-hm80 ${status.version}… ${got}` };
    }
    case 'installing':
      return { text: `Starting the installer for ${status.version}. The app restarts in a few seconds.` };
    case 'failed':
      return { text: status.error, tone: 'warn' };
  }
}
