import type { ProfileView, RealtimeReport } from '../session/session';
import { KEY_LABELS } from './layout';

const mmOf = (um: number) => (um / 1000).toFixed(2);

/**
 * The key that moved last: how far it is down against its travel, where it actuates on the layer shown (the
 * marker), whether it is triggered, and its deepest point and last release.
 */
export function LiveBar({
  realtime: rt,
  profile,
  layer,
  connected,
}: {
  realtime: RealtimeReport | null;
  profile: ProfileView | null;
  layer: number;
  connected: boolean;
}) {
  if (!rt) {
    return (
      <div className="live-bar">
        <span className="dim">Live</span>
        <span className="dim">{connected ? 'Press a key to see how far it travels.' : 'Connect the keyboard to see key travel.'}</span>
      </div>
    );
  }
  const record = profile?.keys[layer]?.[rt.key];
  const travelUm = (profile?.keys[0]?.[rt.key]?.travel ?? 330) * 10;
  // A hard press reads a little past the nominal travel (the switch bottoms out below its calibrated point).
  const down = (um: number) => mmOf(Math.min(um, travelUm));
  const share = (um: number) => `${Math.max(0, Math.min((um * 100) / travelUm, 100))}%`;
  return (
    <div className="live-bar">
      <span className="dim">Live</span>
      <span className="fact">{KEY_LABELS.get(rt.key) ?? rt.key}</span>
      <div className="live-track" aria-hidden="true">
        <div className="live-fill" style={{ width: share(rt.depthUm) }} />
        {record && <div className="live-mark" style={{ left: share((record.init + record.press) * 10) }} />}
      </div>
      <span>
        {down(rt.depthUm)} / {mmOf(travelUm)} mm
      </span>
      <span className="dim">
        deepest {down(rt.deepestUm)} · released at {mmOf(rt.releaseAtUm)}
      </span>
      <span className={rt.triggered ? 'tag live' : 'tag'}>{rt.triggered ? 'triggered' : 'not triggered'}</span>
    </div>
  );
}
