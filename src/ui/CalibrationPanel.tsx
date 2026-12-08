import { useState } from 'react';
import type { SessionState } from '../session/session';
import { session } from '../session/useSession';
import { calibrationKind, type CalibrationKind } from './format';
import { InspectorFooter } from './Inspector';
import { KEYS, KEY_LABELS } from './layout';

interface Props {
  state: SessionState;
  selected: readonly number[];
}

const TEXT: Record<CalibrationKind, string> = {
  ok: 'calibrated',
  failed: 'failed',
  never: 'never calibrated',
  unknown: 'unknown status',
  none: 'not reported',
  measured: 'measured in this run',
  waiting: 'not measured in this run',
};

const name = (key: number) => KEY_LABELS.get(key) ?? `Key ${key}`;

/**
 * The keyboard's calibration as far as it has sent it in this connection, and a calibration run: Start (`19 01`),
 * then Stop and save (`19 00`). The board colours the keys by status while this tab is open, and while calibrating
 * by what this run measured.
 */
export function CalibrationPanel({ state, selected }: Props) {
  const [problem, setProblem] = useState<string | null>(null);
  const report = (sent: Promise<void>) =>
    void sent.then(
      () => setProblem(null),
      (e: unknown) => setProblem(e instanceof Error ? e.message : String(e)),
    );
  const table = state.calibration;
  const calibrating = state.calibrating;
  const reported = table.filter(Boolean).length;
  const measured = KEYS.filter((k) => table[k.index]?.measured);
  const failed = measured.filter((k) => table[k.index]?.status !== 2);
  const counts = { ok: 0, failed: 0, never: 0, unknown: 0, none: 0, measured: 0, waiting: 0 };
  for (const key of KEYS) counts[calibrationKind(table[key.index])]++;
  const first = selected[0];
  const entry = first === undefined ? null : (table[first] ?? null);

  return (
    <section className="panel">
      <h2>
        Calibration
        {calibrating && <span className="tag live">Calibrating</span>}
      </h2>
      <p>
        Calibration teaches the keyboard where each switch rests and where it bottoms out. It is only needed after
        changing switches, or if a key triggers too early or too late.
      </p>
      <p className="note">
        Press Start, then press each key you want to calibrate <strong>slowly all the way down</strong>, let it come
        back up and leave it alone for a second. Keys you do not press keep their old calibration. Stop and save keeps
        the new values; unplugging the keyboard before that throws them away.
      </p>
      <InspectorFooter result={problem ? { text: problem, tone: 'warn' } : null}>
        {calibrating ? (
          <button className="primary" onClick={() => report(session.stopCalibration())}>
            Stop and save
          </button>
        ) : (
          <button className="primary" disabled={!state.liveSettings} onClick={() => report(session.startCalibration())}>
            Start calibration
          </button>
        )}
      </InspectorFooter>
      {!calibrating && !state.liveSettings && (
        <p className="note">Calibration can only run while the keyboard syncs and has reported its settings.</p>
      )}
      {calibrating && (
        <p className="note">
          The keyboard is calibrating. Measured keys turn blue on the board, failed ones red. Other settings are locked
          until you stop.
        </p>
      )}
      {measured.length > 0 && (
        <p className="note">
          {calibrating ? 'Measured in this run' : 'Measured in the last run'}: {measured.length} key(s).
        </p>
      )}
      {failed.length > 0 && (
        <p className="note warn">
          Failed: {failed.map((k) => name(k.index)).join(', ')}. Check that the switch is seated, then press the key
          slowly to the bottom again.
        </p>
      )}

      {reported === 0 ? (
        <p>The keyboard has not sent its calibration table in this connection.</p>
      ) : (
        <>
          <h3>Table</h3>
          <dl className="facts">
            <dt>Reported</dt>
            <dd>
              {reported} of {KEYS.length} keys
            </dd>
            <dt>Calibrated</dt>
            <dd>{counts.ok}</dd>
            <dt>Failed</dt>
            <dd>{counts.failed}</dd>
            <dt>Never calibrated</dt>
            <dd>{counts.never}</dd>
            {counts.unknown > 0 && (
              <>
                <dt>Unknown status</dt>
                <dd>{counts.unknown}</dd>
              </>
            )}
          </dl>
          {first === undefined ? (
            <p>Select a key to see its values.</p>
          ) : (
            <>
              <h3>{name(first)}</h3>
              <dl className="facts">
                <dt>Status</dt>
                <dd>{TEXT[calibrationKind(entry)]}</dd>
                {calibrating && (
                  <>
                    <dt>This run</dt>
                    <dd>{TEXT[calibrationKind(entry, true)]}</dd>
                  </>
                )}
                {entry && (
                  <>
                    <dt>Rest</dt>
                    <dd>{entry.rest}</dd>
                    <dt>Bottom</dt>
                    <dd>{entry.bottom}</dd>
                  </>
                )}
              </dl>
            </>
          )}
        </>
      )}
    </section>
  );
}
