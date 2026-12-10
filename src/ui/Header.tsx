import { useEffect, useRef, useState, type ReactNode } from 'react';
import type { SessionState } from '../session/session';
import { session } from '../session/useSession';
import { formatVersion } from './format';
import type { Result } from './Inspector';
import { headerStatus, UPDATE_EFFECT, updateBlock, updateLine } from './status';

export type Section = 'actuation' | 'keys' | 'socd' | 'lighting' | 'calibration' | 'screen';

/** The sections by what they change; the icons are the mockup's 16 px strokes. */
const GROUPS: readonly { caption: string; tabs: readonly (readonly [Section, string, string])[] }[] = [
  {
    caption: 'Selected keys',
    tabs: [
      ['actuation', 'Actuation', 'M8 2v8M5 7l3 3 3-3M3 13.5h10'],
      ['keys', 'Keys', 'M3 3h10v10H3zM6 7.5h4'],
      ['socd', 'SOCD', 'M2 8h12M5 5 2 8l3 3M11 5l3 3-3 3'],
    ],
  },
  {
    caption: 'Layer',
    tabs: [['lighting', 'Lighting', 'M8 5.5a2.5 2.5 0 1 1 0 5 2.5 2.5 0 1 1 0-5zM8 1.5v2M8 12.5v2M1.5 8h2M12.5 8h2']],
  },
  {
    caption: 'Whole keyboard',
    tabs: [
      ['calibration', 'Calibration', 'M2 12a6 6 0 0 1 12 0M8 12l3-4'],
      ['screen', 'Screen', 'M2 3h12v8H2zM6 14h4'],
    ],
  },
];

export const WHOLE_KEYBOARD: readonly Section[] = ['calibration', 'screen'];

interface Props {
  state: SessionState;
  section: Section;
  onSection: (section: Section) => void;
  /** False while the pairing screen is up: nothing to browse until the user has confirmed. */
  sections: boolean;
  /** While calibrating or uploading, the one section that stays open; the rest is dimmed. */
  lockedTo: Section | null;
  lockReason: string;
  onResult: (result: Result) => void;
}

/** The window's header: status, profile file buttons, Details, and the sections. */
export function Header({ state, section, onSection, sections, lockedTo, lockReason, onResult }: Props) {
  const fileInput = useRef<HTMLInputElement>(null);
  const status = headerStatus(state);

  const importFile = async (file: File) => {
    try {
      await session.importProfile(new Uint8Array(await file.arrayBuffer()), file.name);
      onResult({ text: `Read ${file.name}. Confirm the pairing to make it the master copy.`, tone: 'ok' });
    } catch (e) {
      onResult({ text: e instanceof Error ? e.message : `Could not read ${file.name}.`, tone: 'warn' });
    }
  };

  const exportFile = async () => {
    try {
      const path = await session.saveProfile();
      onResult(path ? { text: `Saved to ${path}.`, tone: 'ok' } : { text: 'Export cancelled.' });
    } catch (e) {
      onResult({ text: e instanceof Error ? e.message : String(e), tone: 'warn' });
    }
  };

  return (
    <header className="win-header">
      <div className="status-row">
        {/* Plain syncing is the normal state and the board's own screen says it: the pill is for everything else. */}
        {status.tone !== 'sync' && (
          <span className={`pill pill-${status.tone}`} role="status">
            {status.pill}
          </span>
        )}
        <span className="status-detail" title={status.detail}>
          {status.detail}
        </span>
        <span className="spacer" />
        <button
          className={state.profile ? '' : 'primary'}
          disabled={lockedTo !== null}
          title={lockedTo ? lockReason : 'Import a profile from a .hmc file'}
          onClick={() => fileInput.current?.click()}
        >
          Import .hmc…
        </button>
        <button disabled={!state.profile} onClick={() => void exportFile()}>
          Export backup…
        </button>
        <input
          ref={fileInput}
          id="import-file"
          type="file"
          accept=".hmc"
          hidden
          onChange={(e) => {
            const file = e.target.files?.[0];
            e.target.value = '';
            if (file) void importFile(file);
          }}
        />
        <button className="icon" popoverTarget="details" aria-label="Keyboard details and app version" title="Details">
          <svg width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.5" aria-hidden="true">
            <circle cx="8" cy="8" r="6.25" />
            <path d="M8 7.2v4M8 4.8v.1" />
          </svg>
        </button>
        <Details state={state} />
      </div>
      <UpdateOffer state={state} />
      {sections && (
        <nav className="sections" aria-label="Sections">
          {GROUPS.map(({ caption, tabs }) => (
            <SectionGroup key={caption} caption={caption}>
              {tabs.map(([id, label, icon]) => {
                const off = lockedTo !== null && id !== lockedTo;
                return (
                  <button
                    key={id}
                    role="tab"
                    aria-selected={section === id}
                    aria-controls="inspector"
                    aria-disabled={off || undefined}
                    title={off ? lockReason : undefined}
                    onClick={() => off || onSection(id)}
                  >
                    <svg width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.5" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
                      <path d={icon} />
                    </svg>
                    {label}
                  </button>
                );
              })}
            </SectionGroup>
          ))}
        </nav>
      )}
    </header>
  );
}

function SectionGroup({ caption, children }: { caption: string; children: ReactNode }) {
  return (
    <div className="section-group" role="tablist" aria-label={caption}>
      {children}
    </div>
  );
}

const SOURCE_TEXT = { imported: 'Imported from a .hmc file, waiting for confirmation', stored: "The app's stored profile" } as const;

const ignore = () => {};

/** Progress of a download; without a length from the server, a bar that only says it is busy. */
function UpdateProgress({ status }: { status: SessionState['update']['status'] }) {
  if (status.kind === 'installing') return <progress />;
  if (status.kind !== 'downloading') return null;
  return status.total ? <progress value={status.received} max={status.total} /> : <progress />;
}

/** The question "install?" under the status row, and then how the install goes, until the user answers. */
function UpdateOffer({ state }: { state: SessionState }) {
  const { status, offer } = state.update;
  if (!offer || status.kind === 'idle') return null;
  const block = updateBlock(state);
  const line = updateLine(status);
  return (
    <div className={`update-strip${status.kind === 'failed' ? ' warn' : ''}`} role="status">
      <p>
        {status.kind === 'available' ? (
          <>
            <b>open-hm80 {status.version} is available.</b> {block ?? UPDATE_EFFECT}
          </>
        ) : (
          line?.text
        )}
      </p>
      <UpdateProgress status={status} />
      {status.kind === 'available' && (
        <>
          <button onClick={() => void session.dismissUpdate().catch(ignore)}>Later</button>
          <button
            className="primary"
            disabled={block !== null}
            title={block ?? undefined}
            onClick={() => void session.installUpdate().catch(ignore)}
          >
            Install and restart
          </button>
        </>
      )}
      {(status.kind === 'failed' || status.kind === 'up-to-date') && <button onClick={() => void session.dismissUpdate().catch(ignore)}>Close</button>}
    </div>
  );
}

/** The "i" popover: what the keyboard says about itself, where the profile lives, and the app's version. */
function Details({ state }: { state: SessionState }) {
  const [version, setVersion] = useState<string | null>(null);
  const [note, setNote] = useState<string | null>(null);
  // Ten clicks on "Firmware" show the diagnostics.
  const [taps, setTaps] = useState(0);
  const debug = taps >= 10;
  const connected = state.phase !== 'disconnected';
  useEffect(() => {
    session.appVersion().then(setVersion, () => setVersion(null));
  }, []);

  const { status, auto } = state.update;
  const busy = status.kind === 'checking' || status.kind === 'downloading' || status.kind === 'installing';
  const line = updateLine(status);
  const block = updateBlock(state);
  const run = (command: Promise<void>) =>
    command.then(
      () => setNote(null),
      (e: unknown) => setNote(e instanceof Error ? e.message : String(e)),
    );

  return (
    <div id="details" className="details" popover="auto" role="dialog" aria-label="Details">
      <h2>Keyboard</h2>
      <dl className="facts">
        <dt>Model</dt>
        <dd>{state.model ?? '—'}</dd>
        <dt onClick={() => setTaps(taps + 1)}>Firmware</dt>
        <dd>
          {state.firmware ? formatVersion(state.firmware) : '—'}
          {state.firmware && (
            <span className={state.firmwareKnown ? 'tag ok' : 'tag warn'}>
              {state.firmwareBroken ? 'reported broken' : state.firmwareKnown ? 'verified' : 'not verified'}
            </span>
          )}
        </dd>
        <dt>Port</dt>
        <dd>{state.port ?? '—'}</dd>
        {debug && (
          <>
            <dt>Heartbeats</dt>
            <dd>{connected ? state.heartbeats : '—'}</dd>
            <dt>Firmware requests</dt>
            <dd>{connected ? state.firmwareRequests : '—'}</dd>
            <dt>Stream realignments</dt>
            {/* The core does not count them. */}
            <dd>—</dd>
            <dt>Paired for firmware</dt>
            <dd>{state.pairedFirmware ? formatVersion(state.pairedFirmware) : '—'}</dd>
          </>
        )}
      </dl>
      {debug && (
        <>
          <h2>Profile</h2>
          <p className="note">
            {state.profileSource ? SOURCE_TEXT[state.profileSource] : 'No profile yet'}. The master copy is the file{' '}
            <code>profile.hmc</code> in <code>%APPDATA%\io.github.ololonly.open-hm80</code>; the last five versions are kept
            next to it as backups.
          </p>
        </>
      )}
      <h2>App</h2>
      <div className="row">
        <span>open-hm80 {version ?? ''}</span>
        <span className="spacer" />
        <button disabled={busy} onClick={() => void run(session.checkForUpdates())}>
          Check for updates
        </button>
      </div>
      {line && <p className={`note${line.tone ? ` ${line.tone}` : ''}`}>{line.text}</p>}
      <UpdateProgress status={status} />
      {status.kind === 'available' && (
        <>
          <p className="note">{block ?? UPDATE_EFFECT}</p>
          <div className="row">
            <button className="primary" disabled={block !== null} onClick={() => void run(session.installUpdate())}>
              Install and restart
            </button>
          </div>
        </>
      )}
      <label className="check">
        <input type="checkbox" checked={auto} onChange={(e) => void run(session.setAutoUpdate(e.target.checked))} />
        Check for updates automatically
      </label>
      {note && <p className="note warn">{note}</p>}
    </div>
  );
}
