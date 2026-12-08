import type { SessionState } from '../session/session';
import { calibrationKind, type CalibrationKind } from './format';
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
};

/**
 * What the keyboard says about its own calibration, as far as it has sent it in this connection. Read only: the app
 * cannot run or change calibration. The board colours the keys by status while this tab is open.
 */
export function CalibrationPanel({ state, selected }: Props) {
  const table = state.calibration;
  const reported = table.filter(Boolean).length;
  if (reported === 0) {
    return (
      <section className="panel">
        <h2>Calibration</h2>
        <p>The keyboard has not sent its calibration table in this connection.</p>
      </section>
    );
  }
  const counts = { ok: 0, failed: 0, never: 0, unknown: 0, none: 0 };
  for (const key of KEYS) counts[calibrationKind(table[key.index])]++;
  const first = selected[0];
  const entry = first === undefined ? null : (table[first] ?? null);
  return (
    <section className="panel">
      <h2>Calibration</h2>
      <p className="note">Read only. Keys are coloured by their status on the board while this tab is open.</p>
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
          <h3>{KEY_LABELS.get(first) ?? `Key ${first}`}</h3>
          <dl className="facts">
            <dt>Status</dt>
            <dd>{TEXT[calibrationKind(entry)]}</dd>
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
    </section>
  );
}
