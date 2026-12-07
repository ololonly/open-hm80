import { useEffect, useState } from 'react';
import { formatVersion } from '../protocol/constants';
import type { DesktopSession } from '../session/desktop';
import type { Attention, SessionState } from '../session/session';

/** What happened, for each reason the desktop app keeps listening. */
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
 * The desktop app's replacement for Start/Stop syncing: once paired, it syncs by itself. When it needs the user,
 * this says why and, where it is safe, asks to confirm which profile becomes the master copy.
 */
export function PairingPanel({ state, session }: { state: SessionState; session: DesktopSession }) {
  const [agreedUnverified, setAgreedUnverified] = useState(false);
  const [problem, setProblem] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const { attention, firmware, pendingImport } = state;

  // A new reason or firmware needs a fresh acknowledgement.
  useEffect(() => {
    setAgreedUnverified(false);
    setProblem(null);
  }, [attention?.kind, firmware?.join('.')]);

  if (state.phase === 'disconnected' || state.phase === 'connecting') {
    return (
      <section className="panel">
        <h2>Waiting for the keyboard</h2>
        <p>The app finds the keyboard by itself and reconnects when it replugs.</p>
        {state.error && <p className="note warn">{state.error}</p>}
      </section>
    );
  }

  const confirmable =
    firmware !== null &&
    (attention === null
      ? state.phase === 'active' && pendingImport !== null
      : ['not-paired', 'firmware-changed', 'profile-changed', 'profile-missing', 'profile-corrupt'].includes(attention.kind) &&
        (pendingImport !== null || (attention.kind !== 'profile-missing' && attention.kind !== 'profile-corrupt')));
  const needsAck = firmware !== null && !state.firmwareKnown;

  const confirmPairing = async () => {
    if (!firmware) return;
    setBusy(true);
    try {
      await session.confirmPairing(firmware);
      setProblem(null);
    } catch (e) {
      setProblem(e instanceof Error ? e.message : String(e));
    } finally {
      setBusy(false);
    }
  };

  return (
    <section className="panel">
      <h2>
        {state.phase === 'active' ? 'Syncing' : attention ? 'The keyboard needs you' : `Listening on ${state.port}`}
      </h2>
      {state.phase === 'active' && (
        <p>
          <span className="web-only">The keyboard follows the stored profile. Changes reach it within a second.</span>
          {state.pulled === 0
            ? ' The keyboard already matched this profile: no key records were overwritten.'
            : ` The keyboard has taken ${state.pulled} key record${state.pulled === 1 ? '' : 's'} so far.`}
        </p>
      )}
      {state.phase === 'listening' && !attention && <p>Listening only, waiting for a few consistent heartbeats.</p>}
      {attention && (
        <p className="note warn">
          {pendingImport !== null && (attention.kind === 'profile-missing' || attention.kind === 'profile-corrupt')
            ? `The imported file ${pendingImport} is waiting for your confirmation below.`
            : explain(attention)}
        </p>
      )}

      {confirmable && firmware && (
        <>
          <h3>Confirm the pairing</h3>
          <dl className="facts">
            <dt>Master copy</dt>
            <dd>{pendingImport !== null ? `the imported file ${pendingImport}` : 'the stored profile'}</dd>
            <dt>Keyboard firmware</dt>
            <dd>{formatVersion(firmware)}</dd>
          </dl>
          <p>
            <strong>This profile overwrites the keyboard's per-key settings.</strong> The keyboard never reports them;
            after you confirm it downloads every layer that differs from this profile (actuation, rapid trigger, key
            mapping). From then on the app syncs by itself whenever the keyboard is connected.
          </p>
          {needsAck && (
            <label className="consent">
              <input type="checkbox" checked={agreedUnverified} onChange={(e) => setAgreedUnverified(e.target.checked)} />
              <span>
                Firmware {formatVersion(firmware)} was never verified with this protocol. I understand the app will
                talk to it anyway.
              </span>
            </label>
          )}
          <div className="row">
            <button
              className="primary"
              disabled={busy || (needsAck && !agreedUnverified)}
              onClick={() => void confirmPairing()}
            >
              Confirm and sync
            </button>
            {pendingImport !== null && (
              <button disabled={busy} onClick={() => void session.discardImport()}>
                Discard the import
              </button>
            )}
          </div>
        </>
      )}
      {problem && <p className="note warn">{problem}</p>}
      {state.pairedFirmware && (
        <p className="note">Paired for firmware {formatVersion(state.pairedFirmware)}.</p>
      )}
    </section>
  );
}
