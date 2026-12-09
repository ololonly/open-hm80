import { useState } from 'react';
import type { SessionState } from '../session/session';
import { session } from '../session/useSession';
import { calibrationCounts } from './board';
import { calibrationKind, type CalibrationKind } from './format';
import { InspectorFooter, Unavailable } from './Inspector';
import { KEYS, KEY_LABELS } from './layout';
import type { EditBlock } from './status';

interface Props {
  state: SessionState;
  /** The key hovered on the board, else the first one selected. */
  shown: number | undefined;
  block: EditBlock | null;
}

/** A key's stored status in words, and the tag's tone: never by colour alone. */
const STATUS: Record<CalibrationKind, [string, string]> = {
  ok: ['Calibrated', 'ok'],
  failed: ['Calibration error', 'error'],
  never: ['Never calibrated', ''],
  unknown: ['Unknown status', ''],
  none: ['Not reported', ''],
  measured: ['Measured in this run', 'ok'],
  waiting: ['Not measured in this run', ''],
};

const keyName = (key: number) => KEY_LABELS.get(key) ?? `Key ${key}`;

const plural = (n: number, one: string, many: string) => `${n} ${n === 1 ? one : many}`;

/**
 * The keyboard's calibration as it sent it in this connection, and a calibration run: Start (`19 01`), then Stop and
 * save (`19 00`). The board colours the keys by status, and while calibrating by what this run measured.
 */
export function CalibrationPanel({ state, shown, block }: Props) {
  const [problem, setProblem] = useState<string | null>(null);
  const report = (sent: Promise<void>) =>
    void sent.then(
      () => setProblem(null),
      (e: unknown) => setProblem(e instanceof Error ? e.message : String(e)),
    );
  const result = problem ? { text: problem, tone: 'warn' as const } : null;
  const table = state.calibration;

  if (state.calibrating) {
    const n = calibrationCounts(table, true);
    const failed = KEYS.filter((k) => calibrationKind(table[k.index], true) === 'failed').map((k) => keyName(k.index));
    return (
      <section className="panel">
        <div className="notice run" role="status">
          <p>
            <b>Press each key you want to fix, slowly, all the way down.</b> Let it come back up and leave it alone for a
            second.
          </p>
          <p>Keys turn blue when they are done. Unplugging the keyboard before Stop loses the new values.</p>
        </div>
        <div className="tiles">
          <p className="tile">
            <b className="done">{n.measured}</b> {n.measured === 1 ? 'key' : 'keys'} done
          </p>
          <p className="tile">
            <b className="failed">{n.failed}</b> {n.failed === 1 ? 'key' : 'keys'} failed
          </p>
          <p className="tile">
            <b>{n.waiting}</b> untouched
          </p>
        </div>
        {failed.length > 0 && (
          <div className="notice error">
            <p>
              <b>{failed.join(', ')} failed.</b> Check that the switch sits firmly, then press it slowly to the bottom
              again.
            </p>
          </div>
        )}
        <p className="note">Untouched keys keep their calibration. Other settings are locked until you stop.</p>
        <p className="note">Closing the window or quitting from the tray stops and saves, like Stop.</p>
        <InspectorFooter
          result={
            result ?? {
              text: n.measured
                ? `Stop saves the ${plural(n.measured, 'key', 'keys')} done.${n.failed ? ' Failed keys keep their old calibration.' : ''}`
                : 'No key is done yet. Stop now and every key keeps its calibration.',
            }
          }
        >
          <button className="primary" onClick={() => report(session.stopCalibration())}>
            Stop and save
          </button>
        </InspectorFooter>
      </section>
    );
  }

  const reported = table.some(Boolean);
  const entry = shown === undefined ? null : (table[shown] ?? null);
  const kind = calibrationKind(entry);
  const [status, tone] = STATUS[kind];

  return (
    <section className="panel">
      {state.calibrationLost && (
        <div className="notice">
          <p>
            <b>Calibration was not saved.</b> The keyboard was unplugged before Stop, so every key keeps its old
            calibration.
          </p>
        </div>
      )}
      {!reported ? (
        <div className="slot placeholder" aria-busy={state.phase !== 'disconnected'}>
          <span aria-hidden="true" style={{ width: '70%' }} />
          <span aria-hidden="true" style={{ width: '45%' }} />
          <span aria-hidden="true" style={{ width: '55%' }} />
          <p className="note">
            {state.phase === 'disconnected'
              ? 'The keyboard sends its calibration table when it connects.'
              : 'Calibration data arrives a few seconds after the keyboard connects. Keys on the board stay neutral until then.'}
          </p>
        </div>
      ) : shown === undefined ? (
        <p className="note">Hover or select a key to see where it rests and where it bottoms out.</p>
      ) : (
        <div className="slot">
          <div className="slot-head">
            <span className="keycap">{keyName(shown)}</span>
            <span className={`tag${tone ? ` ${tone}` : ''}`}>{status}</span>
          </div>
          {entry && (
            <dl className="facts">
              <dt>At rest</dt>
              <dd>
                {entry.rest} <span className="faint">raw</span>
              </dd>
              <dt>Bottomed out</dt>
              <dd>
                {entry.bottom} <span className="faint">raw</span>
              </dd>
            </dl>
          )}
          {kind === 'failed' && (
            <p className="note warn">Check that the switch sits firmly in its socket, then calibrate this key again.</p>
          )}
          {entry?.measured && <p className="note">Measured in the last run of this connection.</p>}
        </div>
      )}
      {state.calibrationLost && (
        <p className="note">Closing the window or quitting from the tray is different: it stops and saves, like Stop.</p>
      )}

      <div className="group">
        <p className="fact">Calibrate keys</p>
        <Unavailable block={block}>
          <p className="note">
            After replacing switches, or when a key triggers too early or too late. You press each key you want to fix
            slowly to the bottom; untouched keys keep their calibration.
          </p>
          <div className="row">
            <button disabled={!state.liveSettings} onClick={() => report(session.startCalibration())}>
              Start calibration
            </button>
          </div>
          {!block && !state.liveSettings && (
            <p className="note">Calibration starts once the keyboard has reported its settings.</p>
          )}
        </Unavailable>
      </div>
      <InspectorFooter result={result} />
    </section>
  );
}
