import { useCallback, useEffect, useMemo, useState } from 'react';
import { session, useSession } from '../session/useSession';
import { CalibrationPanel } from './CalibrationPanel';
import { ActuationPanel } from './ActuationPanel';
import { LAYERS } from './constants';
import { Diagnostics } from './Diagnostics';
import { formatVersion } from './format';
import { KeyboardView } from './KeyboardView';
import { KeysPanel } from './KeysPanel';
import { KEYS, WASD_KEYS } from './layout';
import { LightingPanel } from './LightingPanel';
import { PairingPanel } from './PairingPanel';
import { ProfilePanel } from './ProfilePanel';
import { ScreenPanel } from './ScreenPanel';
import { SocdPanel } from './SocdPanel';

const PHASE_TEXT = {
  disconnected: 'Not connected',
  listening: 'Listening only',
  active: 'Syncing',
} as const;

const ALL_KEYS = KEYS.map((k) => k.index);

export function App() {
  const state = useSession();
  const [layer, setLayer] = useState(0);
  const [selected, setSelected] = useState<ReadonlySet<number>>(new Set());
  const [tab, setTab] = useState<'actuation' | 'lighting' | 'keys' | 'socd' | 'calibration' | 'screen'>(
    'actuation',
  );

  // While the keyboard calibrates or takes a screen image, the window stays on that tab (other tabs are disabled).
  const calibrating = state.calibrating;
  const uploading = state.screenUpload?.state === 'waiting' || state.screenUpload?.state === 'sending';
  const locked = calibrating || uploading;
  const lockReason = calibrating ? 'Stop calibration first' : 'Wait for the screen upload to finish, or cancel it';
  useEffect(() => {
    if (calibrating) setTab('calibration');
  }, [calibrating]);
  useEffect(() => {
    if (uploading) setTab('screen');
  }, [uploading]);

  // Follow the keyboard when its own layer changes (Fn shortcuts), without fighting the user's choice otherwise.
  const keyboardLayer = state.activeLayer;
  useEffect(() => {
    if (keyboardLayer !== null) setLayer(keyboardLayer);
  }, [keyboardLayer]);

  // A tab shows its layer and, while settings are live, also switches the keyboard to it. The Fn layer cannot be
  // the keyboard's layer, so its tab only shows. When the keyboard reports the switch, the effect above is a no-op.
  const chooseLayer = (i: number) => {
    setLayer(i);
    if (state.liveSettings && !locked && i < LAYERS - 1 && i !== keyboardLayer) {
      // A refusal leaves the keyboard where it is; the dot keeps marking its layer.
      session.setActiveLayer(i).catch(() => {});
    }
  };

  const onSelect = useCallback((key: number, additive: boolean) => {
    setSelected((current) => {
      if (!additive) return current.size === 1 && current.has(key) ? new Set() : new Set([key]);
      const next = new Set(current);
      if (!next.delete(key)) next.add(key);
      return next;
    });
  }, []);

  const selectedList = useMemo(() => [...selected].sort((a, b) => a - b), [selected]);
  const screenLines = useMemo(
    (): [string, string] => [
      PHASE_TEXT[state.phase],
      state.firmware ? `firmware ${formatVersion(state.firmware)}` : 'HM80',
    ],
    [state.phase, state.firmware],
  );

  const stuck =
    state.halt === 'firmware-request' || (state.phase === 'disconnected' && state.firmwareRequestSeenAt !== null);

  const stage = (
    <div className="stage">
      <div className="layers" role="tablist" aria-label="Layer shown">
        {Array.from({ length: LAYERS }, (_, i) => (
          <button
            key={i}
            role="tab"
            aria-selected={i === layer}
            title={state.liveSettings && !locked && i < LAYERS - 1 ? 'Show this layer and switch the keyboard to it' : 'Show this layer'}
            onClick={() => chooseLayer(i)}
          >
            {state.profile?.names[i] ?? `Layer ${i + 1}`}
            {keyboardLayer === i && <span className="on-keyboard" title="The keyboard is on this layer" />}
          </button>
        ))}
        <span className="spacer" />
        <button onClick={() => setSelected(new Set(ALL_KEYS))}>Select all</button>
        <button onClick={() => setSelected(new Set(WASD_KEYS))}>WASD</button>
        <button disabled={!selected.size} onClick={() => setSelected(new Set())}>
          Clear selection
        </button>
      </div>
      <KeyboardView
        profile={state.profile}
        layer={layer}
        selected={selected}
        realtime={state.realtime}
        socd={state.socd?.[layer] ?? null}
        calibration={tab === 'calibration' && state.profile ? state.calibration : null}
        calibrating={calibrating}
        screenLines={screenLines}
        onSelect={onSelect}
      />
      <p className="caption">
        {state.profile
          ? 'Numbers show where each key actuates on this layer, in millimetres. A dot marks a key that sends something else than out of the box.'
          : 'Import a profile to see and edit per-key settings.'}
      </p>
    </div>
  );

  const settings = (
    <>
      {state.profile ? (
        <>
          <div className="tabs" role="tablist" aria-label="Settings">
            {(
              [
                ['actuation', 'Actuation'],
                ['lighting', 'Lighting'],
                ['keys', 'Keys'],
                ['socd', 'SOCD'],
              ] as const
            ).map(([id, label]) => (
              <button
                key={id}
                role="tab"
                aria-selected={tab === id}
                disabled={locked}
                title={locked ? lockReason : undefined}
                onClick={() => setTab(id)}
              >
                {label}
              </button>
            ))}
            <button
              role="tab"
              aria-selected={tab === 'calibration'}
              disabled={uploading}
              title={uploading ? lockReason : undefined}
              onClick={() => setTab('calibration')}
            >
              Calibration
            </button>
            <button
              role="tab"
              aria-selected={tab === 'screen'}
              disabled={calibrating}
              title={calibrating ? lockReason : undefined}
              onClick={() => setTab('screen')}
            >
              Screen
            </button>
          </div>
          {tab === 'actuation' ? (
            <ActuationPanel
              profile={state.profile}
              layer={layer}
              selected={selectedList}
              syncing={state.phase === 'active'}
            />
          ) : tab === 'lighting' ? (
            <LightingPanel state={state} layer={layer} />
          ) : tab === 'keys' ? (
            <KeysPanel state={state} profile={state.profile} layer={layer} selected={selectedList} />
          ) : tab === 'calibration' ? (
            <CalibrationPanel state={state} selected={selectedList} />
          ) : tab === 'screen' ? (
            <ScreenPanel state={state} />
          ) : (
            <SocdPanel state={state} layer={layer} selected={selectedList} />
          )}
        </>
      ) : (
        <section className="panel">
          <h2>Settings</h2>
          <p>Actuation, lighting and key assignments appear here once a profile is chosen.</p>
        </section>
      )}
    </>
  );

  return (
    <main className="desktop">
      <header>
        <h1>HM80 configurator</h1>
        <p className={`phase phase-${state.phase}`} role="status">
          {PHASE_TEXT[state.phase]}
        </p>
      </header>

      {stuck && (
        <div className="banner" role="alert">
          <strong>The keyboard is asking for a firmware image.</strong> It will not type and reconnects every ten
          seconds or so until it gets one. This app never sends firmware and has stopped answering. The official HM
          Driver on Windows (not in a virtual machine) can install it.
        </div>
      )}
      {state.halt === 'identity-changed' && (
        <div className="banner" role="alert">
          <strong>Syncing stopped.</strong> A heartbeat reported a different model or firmware version than before.
          Echoing a wrong version would start a firmware update, so the app went silent. Disconnect and connect again.
        </div>
      )}

      <div className="desk">
        <div className="main-col">
          {stage}
          <div className="below">
            <ProfilePanel state={state} />
            <Diagnostics state={state} />
          </div>
        </div>
        <aside className="side">
          <PairingPanel state={state} />
          {settings}
        </aside>
      </div>
    </main>
  );
}
