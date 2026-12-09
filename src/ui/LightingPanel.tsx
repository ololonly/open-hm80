import { useId, useState } from 'react';
import type { SessionState } from '../session/session';
import { session } from '../session/useSession';
import { ColorField } from './ColorField';
import { CommitSlider } from './CommitSlider';
import { BACKLIGHT_EFFECTS, LIGHTBAR_EFFECTS } from './constants';
import { byteToHue, hexToHueSat, hsvToHex, hueToByte } from './format';
import { InspectorFooter, Unavailable } from './Inspector';
import type { EditBlock } from './status';

/**
 * Lighting struct of a layer: [0] effect in bits 0-3, light bar effect in bits 4-6, custom overlay in bit 7;
 * [1] hue; [2] saturation; [3] brightness; [4] speed.
 * Global block bytes shown here: [2] lights on in bit 7 and auto-off minutes in bits 0-6; [3] indicator light;
 * [7] Win-key lock, one bit per layer. Each is changed by its own command, which changes only that setting.
 */
export function LightingPanel({ state, layer, block }: { state: SessionState; layer: number; block: EditBlock | null }) {
  const id = useId();
  const [problem, setProblem] = useState<string | null>(null);
  const struct = state.lighting[layer];
  const globals = state.globals;

  if (!state.liveSettings || !struct || !globals) {
    return (
      <section className="panel">
        {/* The header line says why nothing is shown yet. */}
        <Unavailable block={block}>{null}</Unavailable>
      </section>
    );
  }

  const report = (sent: Promise<void>) =>
    void sent.then(
      () => setProblem(null),
      (e: unknown) => setProblem(e instanceof Error ? e.message : String(e)),
    );
  const setLight = (edit: (s: Uint8Array) => void) => {
    const next = struct.slice();
    edit(next);
    report(session.setLighting(layer, next));
  };
  const autoOff = globals[2]! & 0x7f;

  return (
    <section className="panel">
      <Unavailable block={block}>
        <div className="field">
          <label htmlFor={`${id}-effect`}>Backlight effect</label>
          <select
            id={`${id}-effect`}
            value={struct[0]! & 0x0f}
            onChange={(e) => setLight((s) => (s[0] = (s[0]! & 0xf0) | Number(e.target.value)))}
          >
            {BACKLIGHT_EFFECTS.map((name, i) => (
              <option key={name} value={i}>{name}</option>
            ))}
          </select>
        </div>
        <div className="field">
          <label htmlFor={`${id}-color`}>Color</label>
          <ColorField
            id={`${id}-color`}
            value={hsvToHex(byteToHue(struct[1]!), struct[2]!)}
            onCommit={(hex) => {
              const { hue, sat } = hexToHueSat(hex);
              setLight((s) => ((s[1] = hueToByte(hue)), (s[2] = sat)));
            }}
          />
        </div>
        <div className="field">
          <label htmlFor={`${id}-brightness`}>Brightness</label>
          <CommitSlider id={`${id}-brightness`} max={255} value={struct[3]!} onCommit={(v) => setLight((s) => (s[3] = v))} />
        </div>
        <div className="field">
          <label htmlFor={`${id}-speed`}>Speed</label>
          <CommitSlider id={`${id}-speed`} max={255} value={struct[4]!} onCommit={(v) => setLight((s) => (s[4] = v))} />
        </div>
        <div className="field">
          <label htmlFor={`${id}-bar`}>Light bar effect</label>
          <select
            id={`${id}-bar`}
            value={(struct[0]! >> 4) & 7}
            onChange={(e) => setLight((s) => (s[0] = (s[0]! & 0x8f) | (Number(e.target.value) << 4)))}
          >
            {LIGHTBAR_EFFECTS.map((name, i) => (
              <option key={name} value={i}>{name}</option>
            ))}
          </select>
        </div>
        <label className="check">
          <input
            type="checkbox"
            checked={(globals[7]! & (1 << layer)) !== 0}
            onChange={(e) => report(session.setWinLock(layer, e.target.checked))}
          />
          Win key locked on this layer
        </label>

        <h3>Whole keyboard</h3>
        <label className="check">
          <input
            type="checkbox"
            checked={(globals[2]! & 0x80) !== 0}
            onChange={(e) => report(session.setLightsOn(e.target.checked))}
          />
          Lights on
        </label>
        <div className="field">
          <label htmlFor={`${id}-autooff`}>Turn lights off after</label>
          <CommitSlider
            id={`${id}-autooff`}
            max={60}
            value={autoOff}
            onCommit={(v) => report(session.setAutoOff(v))}
          />
          <output htmlFor={`${id}-autooff`}>{autoOff === 0 ? 'Never' : `${autoOff} min`}</output>
        </div>
        <label className="check">
          <input type="checkbox" checked={globals[3] !== 0} onChange={(e) => report(session.setIndicator(e.target.checked))} />
          Indicator light on
        </label>
      </Unavailable>
      <InspectorFooter result={problem ? { text: problem, tone: 'warn' } : null} />
    </section>
  );
}
