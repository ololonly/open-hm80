import type { SessionState } from '../session/session';
import { formatVersion } from './format';
import { KEY_LABELS } from './layout';

/** What the keyboard says about itself, and the key being pressed. */
export function Diagnostics({ state }: { state: SessionState }) {
  const rt = state.realtime;
  const connected = state.phase === 'listening' || state.phase === 'active';
  return (
    <section className="panel">
      <h2>Keyboard</h2>
      <dl className="facts">
        <dt>Model</dt>
        <dd>{state.model ?? '—'}</dd>
        <dt>Firmware</dt>
        <dd>
          {state.firmware ? formatVersion(state.firmware) : '—'}
          {state.firmware && (
            <span className={state.firmwareKnown ? 'tag ok' : 'tag warn'}>
              {state.firmwareBroken ? 'reported broken' : state.firmwareKnown ? 'verified' : 'not verified'}
            </span>
          )}
        </dd>
        <dt>Heartbeats</dt>
        <dd>{connected ? state.heartbeats : '—'}</dd>
        <dt>Firmware requests</dt>
        <dd>{connected ? state.firmwareRequests : '—'}</dd>
        <dt>Stream realignments</dt>
        {/* The core does not count them. */}
        <dd>—</dd>
      </dl>

      <h3>Key travel</h3>
      {/* Both states share one grid cell, so the section is as tall as the taller one and never jumps. */}
      <div className="travel">
        <dl className="facts" style={rt ? undefined : { visibility: 'hidden' }} aria-hidden={rt ? undefined : true}>
          <dt>Key</dt>
          <dd>
            {rt ? (KEY_LABELS.get(rt.key) ?? rt.key) : '—'}
            <span className={rt?.triggered ? 'tag live' : 'tag'}>{rt?.triggered ? 'triggered' : 'not triggered'}</span>
          </dd>
          <dt>Depth</dt>
          <dd>{((rt?.depthUm ?? 0) / 1000).toFixed(2)} mm</dd>
          <dt>Deepest</dt>
          <dd>{((rt?.deepestUm ?? 0) / 1000).toFixed(2)} mm</dd>
          <dt>Last release at</dt>
          <dd>{((rt?.releaseAtUm ?? 0) / 1000).toFixed(2)} mm</dd>
        </dl>
        {!rt && (
          <p className="note">{connected ? 'Press a key to see how far it travels.' : 'Connect the keyboard to see key travel.'}</p>
        )}
      </div>
    </section>
  );
}
