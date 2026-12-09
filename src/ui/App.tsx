import { useCallback, useEffect, useMemo, useState } from 'react';
import { session, useSession } from '../session/useSession';
import { CalibrationPanel } from './CalibrationPanel';
import { ActuationPanel } from './ActuationPanel';
import { LAYERS } from './constants';
import { calibrationLine, inspectorLine, screenLine } from './describe';
import { formatVersion } from './format';
import { Header, WHOLE_KEYBOARD, type Section } from './Header';
import { InspectorContext, type Result } from './Inspector';
import { BoardLegend, KeyboardView } from './KeyboardView';
import { KeysPanel } from './KeysPanel';
import { LayerBar } from './LayerBar';
import { KEYS, KEY_LABELS, WASD_KEYS } from './layout';
import { LightingPanel } from './LightingPanel';
import { LiveBar } from './LiveBar';
import { PairingPanel } from './PairingPanel';
import { ScreenPanel, type ChosenImage } from './ScreenPanel';
import { SocdPanel } from './SocdPanel';
import { editBlock, layerNote, pairingView, uploadPercent, uploadRunning } from './status';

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
  const [hovered, setHovered] = useState<number | null>(null);
  const [screenImage, setScreenImage] = useState<ChosenImage | null>(null);
  const [section, setSection] = useState<Section>('actuation');
  const [result, setResult] = useState<Result | null>(null);
  const [actions, setActions] = useState<HTMLElement | null>(null);
  // The pairing screen stands in for the workspace until the user picks a section; Review pairing brings it back.
  const [browsing, setBrowsing] = useState(false);
  const reviewPairing = useCallback(() => setBrowsing(false), []);
  const inspector = useMemo(() => ({ actions, setResult, reviewPairing }), [actions, reviewPairing]);
  const pairing = pairingView(state);
  // A new reason to ask shows the pairing screen again.
  useEffect(() => setBrowsing(false), [state.phase, state.attention?.kind, state.pendingImport]);
  const chooseSection = (s: Section) => {
    setSection(s);
    setBrowsing(true);
  };

  // While the keyboard calibrates or takes a screen image, the window stays on that section (the others are dimmed).
  const calibrating = state.calibrating;
  const uploading = uploadRunning(state);
  const locked = calibrating || uploading;
  const lockedTo: Section | null = calibrating ? 'calibration' : uploading ? 'screen' : null;
  const lockReason = calibrating ? 'Stop calibration first' : 'Wait for the screen upload to finish, or cancel it';
  useEffect(() => {
    if (lockedTo) setSection(lockedTo);
  }, [lockedTo]);
  // The board reports hovering only on Calibration: forget a key left while another section was open.
  useEffect(() => setHovered(null), [section]);

  // Follow the keyboard when its own layer changes (Fn shortcuts), without fighting the user's choice otherwise.
  const keyboardLayer = state.activeLayer;
  useEffect(() => {
    if (keyboardLayer !== null) setLayer(keyboardLayer);
  }, [keyboardLayer]);

  // A tab shows its layer and, while settings are live, also switches the keyboard to it. The Fn layer cannot be
  // the keyboard's layer, so its tab only shows. When the keyboard reports the switch, the effect above is a no-op.
  const switches = state.liveSettings && !locked;
  const chooseLayer = (i: number) => {
    setLayer(i);
    if (switches && i < LAYERS - 1 && i !== keyboardLayer) {
      // A refusal leaves the keyboard where it is; the dot keeps marking its layer.
      session.setActiveLayer(i).catch(() => {});
    }
  };
  const layerName = (i: number) => state.profile?.names[i] ?? `Layer ${i + 1}`;

  const onSelect = useCallback((key: number, additive: boolean) => {
    setSelected((current) => {
      if (!additive) return current.size === 1 && current.has(key) ? new Set() : new Set([key]);
      const next = new Set(current);
      if (!next.delete(key)) next.add(key);
      return next;
    });
  }, []);

  const selectedList = useMemo(() => [...selected].sort((a, b) => a - b), [selected]);
  const keyNames = selectedList.map((k) => KEY_LABELS.get(k) ?? `Key ${k}`);
  const keysText = !selectedList.length
    ? 'no keys selected'
    : selectedList.length <= 3
      ? keyNames.join(', ')
      : `${selectedList.length} keys`;
  const whole = WHOLE_KEYBOARD.includes(section);
  // Calibration shows the hovered key, else the first selected one.
  const calibrationKey = hovered ?? selectedList[0];
  const scope =
    section === 'calibration' && calibrationKey !== undefined && !calibrating
      ? `Whole keyboard · ${KEY_LABELS.get(calibrationKey) ?? `Key ${calibrationKey}`}`
      : whole
        ? 'Whole keyboard'
        : section === 'lighting' ? layerName(layer) : `${layerName(layer)} · ${keysText}`;

  // The board's screen says what the keyboard is busy with, like the mockups.
  const percent = uploading ? uploadPercent(state.screenUpload!) : 0;
  const screenLines = useMemo(
    (): [string, string] =>
      calibrating
        ? ['Calibrating', 'press keys']
        : uploading
          ? ['Uploading', `${percent}%`]
          : [PHASE_TEXT[state.phase], state.firmware ? `firmware ${formatVersion(state.firmware)}` : 'HM80'],
    [calibrating, uploading, percent, state.phase, state.firmware],
  );

  const socd = state.socd?.[layer] ?? null;
  const block = editBlock(state);
  const records = state.profile ? selectedList.map((k) => state.profile!.keys[layer]![k]!) : [];
  const line = !state.profile
    ? ''
    : section === 'calibration'
      ? calibrationLine(state)
      : section === 'screen'
        ? screenLine(state.screenUpload, screenImage)
        : inspectorLine(section, layer, records, state.liveSettings ? state.lighting[layer] ?? null : null);

  const stuck =
    state.halt === 'firmware-request' || (state.phase === 'disconnected' && state.firmwareRequestSeenAt !== null);

  const panel = !state.profile ? (
    <section className="panel">
      <h2>No profile yet</h2>
      <p>
        The HM80 never reports its per-key settings, so the computer holds the master copy. If you used the official
        driver, import its file with Import .hmc… above to keep your settings: <code>Documents\config.m14.hmc</code>.
      </p>
      <p className="note">Actuation, lighting and key assignments appear here once a profile is chosen.</p>
    </section>
  ) : section === 'actuation' ? (
    <ActuationPanel profile={state.profile} layer={layer} selected={selectedList} block={block} />
  ) : section === 'lighting' ? (
    <LightingPanel state={state} layer={layer} block={block} />
  ) : section === 'keys' ? (
    <KeysPanel state={state} profile={state.profile} layer={layer} selected={selectedList} block={block} />
  ) : section === 'calibration' ? (
    <CalibrationPanel state={state} shown={calibrationKey} block={block} />
  ) : section === 'screen' ? (
    <ScreenPanel state={state} image={screenImage} onImage={setScreenImage} block={block} />
  ) : (
    <SocdPanel state={state} layer={layer} selected={selectedList} block={block} onShowLayer={chooseLayer} />
  );

  const banners = (
    <>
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
    </>
  );

  return (
    <main className="window">
      <Header
        state={state}
        section={section}
        onSection={chooseSection}
        lockedTo={lockedTo}
        lockReason={lockReason}
        onResult={setResult}
      />

      {pairing && !browsing ? (
        <PairingPanel state={state} view={pairing} screenLines={screenLines} result={result}>
          {banners}
        </PairingPanel>
      ) : (
        <div className="workspace">
          <div className="board-col">
            {banners}
            <LayerBar
              name={layerName}
              shown={layer}
              active={keyboardLayer}
              switches={switches}
              dimmed={whole ? 'Calibration and Screen apply to the whole keyboard, not to a layer' : null}
              note={layerNote(state, layer, LAYERS - 1, locked, layerName)}
              onChoose={chooseLayer}
            />
            <KeyboardView
              section={section}
              profile={state.profile}
              layer={layer}
              selected={selected}
              realtime={state.realtime}
              socd={socd}
              calibration={state.calibration}
              calibrating={calibrating}
              screenLines={screenLines}
              onSelect={onSelect}
              onHover={section === 'calibration' ? setHovered : undefined}
            />
            <div className="selection">
              <span className="fact">
                {selectedList.length} key{selectedList.length === 1 ? '' : 's'} selected
              </span>
              {selectedList.length > 0 && selectedList.length <= 6 && <span className="dim">{keyNames.join(', ')}</span>}
              {selectedList.length < 2 && <span className="dim">Shift-click adds keys</span>}
              <span className="spacer" />
              <button onClick={() => setSelected(new Set(ALL_KEYS))}>All</button>
              <button onClick={() => setSelected(new Set(WASD_KEYS))}>WASD</button>
              <button disabled={!selected.size} onClick={() => setSelected(new Set())}>
                Clear
              </button>
            </div>
            <BoardLegend
              section={section}
              profile={state.profile}
              layer={layer}
              socd={socd}
              calibration={state.calibration}
              calibrating={calibrating}
            />
            <LiveBar realtime={state.realtime} profile={state.profile} layer={layer} connected={state.phase !== 'disconnected'} />
          </div>

          <aside className="inspector" id="inspector" role="tabpanel" aria-label={scope}>
            <div className="inspector-head">
              <p className="fact">{scope}</p>
              {line && <p className="caption">{line}</p>}
            </div>
            <InspectorContext.Provider value={inspector}>
              <div className="inspector-body">{panel}</div>
            </InspectorContext.Provider>
            <div className="inspector-foot">
              <p role="status" className={`result${result?.tone ? ` ${result.tone}` : ''}`}>
                {result?.text}
              </p>
              <div className="actions" ref={setActions} />
            </div>
          </aside>
        </div>
      )}
    </main>
  );
}
