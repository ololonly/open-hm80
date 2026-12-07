import { useState } from 'react';
import { formatVersion } from '../protocol/constants';
import type { SessionState } from '../session/session';
import { desktop, session } from '../session/useSession';

/** Connecting, and the explicit step from listening to syncing, with what that step does spelled out. */
export function ConnectionPanel({ state }: { state: SessionState }) {
  const [agreedFirmware, setAgreedFirmware] = useState(false);
  const [agreedFactory, setAgreedFactory] = useState(false);
  const [problem, setProblem] = useState<string | null>(null);

  if (desktop) {
    return (
      <section className="panel">
        <h2>{state.phase === 'listening' ? `Listening on ${state.port}` : 'Waiting for the keyboard'}</h2>
        <p>
          The desktop app only listens for now: it reads what the keyboard reports and sends it nothing. Profiles,
          syncing and lighting are not available here yet. It finds the keyboard by itself and reconnects when it
          replugs.
        </p>
        {state.error && <p className="note warn">{state.error}</p>}
      </section>
    );
  }

  if (!state.supported) {
    return (
      <section className="panel">
        <h2>This browser cannot reach the keyboard</h2>
        <p>
          The app talks to the HM80 through the Web Serial API, which Chrome and Edge on desktop provide. Open this
          page in one of them.
        </p>
      </section>
    );
  }

  if (state.phase === 'disconnected' || state.phase === 'connecting') {
    return (
      <section className="panel">
        <h2>Connect the keyboard</h2>
        <p>
          Close the official HM Driver first, including its tray icon: only one program can hold the keyboard's port.
          Connecting only listens. Nothing is sent to the keyboard until you start syncing.
        </p>
        <button className="primary" disabled={state.phase === 'connecting'} onClick={() => void session.connect()}>
          {state.phase === 'connecting' ? 'Connecting…' : 'Connect keyboard'}
        </button>
        {state.error && <p className="note warn">{state.error}</p>}
      </section>
    );
  }

  if (state.phase === 'active') {
    return (
      <section className="panel">
        <h2>Syncing</h2>
        <p>
          The keyboard follows this profile. Changes reach it within a second.
          {state.pulled > 0 && ` It has taken ${state.pulled} key record${state.pulled === 1 ? '' : 's'} so far.`}
        </p>
        <div className="row">
          <button onClick={() => session.deactivate()}>Stop syncing</button>
          <button onClick={() => void session.disconnect()}>Disconnect</button>
        </div>
      </section>
    );
  }

  const needsFirmwareConsent = state.firmware !== null && !state.firmwareKnown && !state.firmwareAccepted;
  const needsFactoryConsent = state.profileSource === 'factory';
  const blocker =
    state.activationBlocker ??
    (!state.profile ? 'Choose a profile below first.' : null) ??
    (needsFirmwareConsent && !agreedFirmware ? 'Confirm the firmware notice.' : null) ??
    (needsFactoryConsent && !agreedFactory ? 'Confirm the factory profile notice.' : null);

  const start = () => {
    try {
      session.activate(agreedFirmware);
      setProblem(null);
    } catch (e) {
      setProblem(e instanceof Error ? e.message : String(e));
    }
  };

  return (
    <section className="panel">
      <h2>Listening only</h2>
      <p>
        The app reads what the keyboard reports and sends nothing. To change settings, start syncing: the keyboard
        then compares its per-key settings with the profile here and takes every layer that differs.
      </p>
      {needsFirmwareConsent && (
        <label className="consent">
          <input type="checkbox" checked={agreedFirmware} onChange={(e) => setAgreedFirmware(e.target.checked)} />
          <span>
            Firmware {formatVersion(state.firmware!)} was never verified with this protocol
            {state.firmwareBroken && ' and the reference driver reports it as broken'}. Sync anyway.
          </span>
        </label>
      )}
      {needsFactoryConsent && (
        <label className="consent">
          <input type="checkbox" checked={agreedFactory} onChange={(e) => setAgreedFactory(e.target.checked)} />
          <span>
            The profile is the factory default. If this keyboard was customized, its actuation and key mapping will
            be replaced by the defaults.
          </span>
        </label>
      )}
      <div className="row">
        <button className="primary" disabled={blocker !== null} onClick={start}>
          Start syncing
        </button>
        <button onClick={() => void session.disconnect()}>Disconnect</button>
      </div>
      {blocker && <p className="note">{blocker}</p>}
      {problem && <p className="note warn">{problem}</p>}
    </section>
  );
}
