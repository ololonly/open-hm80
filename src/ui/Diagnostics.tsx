import { formatVersion } from '../protocol/constants';
import { KEY_LABELS } from '../protocol/layout';
import type { SessionState } from '../session/session';
import { desktop } from '../session/useSession';

const time = (at: number): string => new Date(at).toLocaleTimeString(undefined, { hour12: false });

/** What the keyboard says about itself, the key being pressed, and the raw packets behind it. */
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
        <dd>{connected ? (state.desyncs ?? '—') : '—'}</dd>
      </dl>

      <h3>Key travel</h3>
      {/* Desktop: both states share one grid cell, so the section is as tall as the taller one and never jumps. */}
      <div className={desktop ? 'travel' : undefined}>
        {(rt || desktop) && (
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
        )}
        {!rt && (
          <p className="note">{connected ? 'Press a key to see how far it travels.' : 'Connect the keyboard to see key travel.'}</p>
        )}
      </div>

      {/* The desktop core publishes no packet log. */}
      {!desktop && (
        <details>
          <summary>Packet log ({state.log.length})</summary>
          <p className="note">
            A packet is listed when it differs from the previous one of the same kind. First byte is the command,
            last byte the checksum.
          </p>
          <ol className="log">
            {state.log
              .slice(-60)
              .reverse()
              .map((entry, i) => (
                <li key={`${entry.at}-${i}`} className={entry.direction}>
                  <span>{time(entry.at)}</span>
                  <span>{entry.direction === 'in' ? 'from keyboard' : 'to keyboard'}</span>
                  <code>{entry.hex}</code>
                </li>
              ))}
          </ol>
        </details>
      )}
    </section>
  );
}
