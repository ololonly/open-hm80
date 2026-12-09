import { useEffect, useState, type ReactNode } from 'react';
import type { SessionState } from '../session/session';
import { session } from '../session/useSession';
import { formatVersion } from './format';
import type { Result } from './Inspector';
import { KeyboardView } from './KeyboardView';
import type { PairingStep, PairingView } from './status';

const NO_KEYS: ReadonlySet<number> = new Set();
const ignore = () => {};

interface Props {
  state: SessionState;
  view: PairingView;
  screenLines: readonly [string, string];
  /** The window's result line: what became of an import. */
  result: Result | null;
  /** The window's banners, above everything. */
  children?: ReactNode;
}

/**
 * The first connection, and every later case that needs the user: the keyboard, the profile and the confirmation as
 * three steps. There are no Start/Stop syncing buttons: once paired, the app syncs by itself.
 */
export function PairingPanel({ state, view, screenLines, result, children }: Props) {
  const [agreedUnverified, setAgreedUnverified] = useState(false);
  const [problem, setProblem] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const { attention, firmware, pendingImport } = state;

  // A new reason or firmware needs a fresh acknowledgement.
  useEffect(() => {
    setAgreedUnverified(false);
    setProblem(null);
  }, [attention?.kind, firmware?.join('.')]);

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
    <section className="pairing" aria-labelledby="pairing-heading">
      {children}
      <div className="pairing-head">
        <h1 id="pairing-heading">{view.heading}</h1>
        <p>{view.lead}</p>
      </div>

      <ol className="steps">
        {view.steps.map((step, i) => (
          <Step key={i} step={step} n={i + 1} />
        ))}
      </ol>

      <div className="pairing-board">
        <KeyboardView
          section="lighting"
          profile={null}
          layer={0}
          selected={NO_KEYS}
          realtime={state.realtime}
          socd={null}
          calibration={[]}
          calibrating={false}
          screenLines={screenLines}
          onSelect={ignore}
        />
      </div>

      <div className="pairing-card">
        {view.reason && <div className="notice"><p>{view.reason}</p></div>}
        <div className="pairing-facts">
          <dl className="facts">
            <dt>Master copy</dt>
            <dd className="fact">
              {pendingImport !== null ? `${pendingImport} (imported)` : state.profileStatus === 'ok' ? 'the stored profile' : '—'}
            </dd>
            <dt>Keyboard firmware</dt>
            <dd className="fact">{firmware ? formatVersion(firmware) : '—'}</dd>
            {state.pairedFirmware && (
              <>
                <dt>Paired for firmware</dt>
                <dd>{formatVersion(state.pairedFirmware)}</dd>
              </>
            )}
            <dt>Backups</dt>
            <dd>kept next to profile.hmc, last five</dd>
          </dl>
          <div className="notice">
            <p>
              <b>This profile overwrites the keyboard's per-key settings.</b> The keyboard never reports them, so after
              you confirm it downloads every layer that differs: actuation, rapid trigger, key mapping.
            </p>
          </div>
        </div>
        {needsAck && view.confirmable && firmware && (
          <label className="consent">
            <input type="checkbox" checked={agreedUnverified} onChange={(e) => setAgreedUnverified(e.target.checked)} />
            <span>
              Firmware {formatVersion(firmware)} was never verified with this protocol. I understand the app will talk
              to it anyway.
            </span>
          </label>
        )}
        <div className="row">
          <button
            className="primary"
            disabled={busy || !view.confirmable || (needsAck && !agreedUnverified)}
            onClick={() => void confirmPairing()}
          >
            Confirm and sync
          </button>
          {/* The header's file input, so an import ends the same way from either button. */}
          <button disabled={busy} onClick={() => document.getElementById('import-file')?.click()}>
            {pendingImport !== null ? 'Choose another file…' : 'Import .hmc…'}
          </button>
          {pendingImport !== null && (
            <button disabled={busy} onClick={() => void session.discardImport()}>
              Discard the import
            </button>
          )}
          <span className="spacer" />
          <span className="note">After this the app syncs by itself. It asks again only if the firmware or the profile changes.</span>
        </div>
        <p role="status" className={`result${problem ? ' warn' : result?.tone ? ` ${result.tone}` : ''}`}>
          {problem ?? result?.text}
        </p>
      </div>
    </section>
  );
}

function Step({ step, n }: { step: PairingStep; n: number }) {
  return (
    <li className={`step ${step.status}`} aria-current={step.status === 'current' ? 'step' : undefined}>
      <span className="step-mark" aria-hidden="true">
        {step.status === 'done' ? (
          <svg width="14" height="14" viewBox="0 0 14 14" fill="none" stroke="currentColor" strokeWidth="2">
            <path d="M2.5 7.5l3 3 6-7" />
          </svg>
        ) : step.status === 'blocked' ? (
          '!'
        ) : (
          n
        )}
      </span>
      <span>
        <b>{step.title}</b>
        <br />
        <span className="caption">{step.detail}</span>
      </span>
    </li>
  );
}
