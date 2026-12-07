import { useId, useState } from 'react';
import { BACKLIGHT_EFFECTS, LIGHTBAR_EFFECTS } from '../protocol/constants';
import type { SessionState } from '../session/session';
import { session } from '../session/useSession';
import { ColorField } from './ColorField';
import { CommitSlider } from './CommitSlider';
import { byteToHue, hexToHueSat, hsvToHex, hueToByte } from './format';

/**
 * Lighting struct of a layer: [0] effect in bits 0-3, light bar effect in bits 4-6, custom overlay in bit 7;
 * [1] hue; [2] saturation; [3] brightness; [4] speed.
 * Global block bytes used here: [2] lights on in bit 7 and auto-off minutes in bits 0-6; [3] indicator light;
 * [7] Win-key lock, one bit per layer.
 */
export function LightingPanel({ state, layer }: { state: SessionState; layer: number }) {
  const id = useId();
  const [problem, setProblem] = useState<string | null>(null);
  const struct = state.lighting[layer];
  const globals = state.globals;

  if (!state.liveSettings || !struct || !globals) {
    return (
      <section className="panel">
        <h2>Lighting</h2>
        <p>
          Lighting is read from the keyboard itself, which only reports it while syncing. It appears here once the
          keyboard syncs.
        </p>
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
  const setGlobal = (edit: (g: Uint8Array) => void) => {
    const next = globals.slice();
    edit(next);
    report(session.setGlobals(next));
  };
  const autoOff = globals[2]! & 0x7f;

  return (
    <section className="panel">
      <h2>Lighting</h2>
      <h3>{state.profile?.name(layer) ?? `Layer ${layer + 1}`}</h3>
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
          onChange={(e) => setGlobal((g) => (g[7] = (g[7]! & ~(1 << layer)) | (e.target.checked ? 1 << layer : 0)))}
        />
        Win key locked on this layer
      </label>

      <h3>Whole keyboard</h3>
      <label className="check">
        <input
          type="checkbox"
          checked={(globals[2]! & 0x80) !== 0}
          onChange={(e) => setGlobal((g) => (g[2] = (g[2]! & 0x7f) | (e.target.checked ? 0x80 : 0)))}
        />
        Lights on
      </label>
      <div className="field">
        <label htmlFor={`${id}-autooff`}>Turn lights off after</label>
        <CommitSlider
          id={`${id}-autooff`}
          max={60}
          value={autoOff}
          onCommit={(v) => setGlobal((g) => (g[2] = (g[2]! & 0x80) | v))}
        />
        <output htmlFor={`${id}-autooff`}>{autoOff === 0 ? 'Never' : `${autoOff} min`}</output>
      </div>
      <label className="check">
        <input type="checkbox" checked={globals[3] !== 0} onChange={(e) => setGlobal((g) => (g[3] = e.target.checked ? 1 : 0))} />
        Indicator light on
      </label>
      {problem && <p className="note warn">{problem}</p>}
    </section>
  );
}
