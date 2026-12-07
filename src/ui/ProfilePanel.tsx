import { useRef, useState } from 'react';
import { Profile } from '../protocol/profile';
import type { SessionState } from '../session/session';
import { desktop, desktopSession, session, webSession } from '../session/useSession';

const SOURCE_TEXT = {
  imported: 'Imported from a .hmc file.',
  factory: 'Factory defaults.',
  stored: "The app's stored profile.",
} as const;

/** Where the master copy of the per-key settings comes from, and a way to keep a backup of it. */
export function ProfilePanel({ state }: { state: SessionState }) {
  const fileInput = useRef<HTMLInputElement>(null);
  const [message, setMessage] = useState<string | null>(null);
  const syncing = state.phase === 'active';

  const importFile = async (file: File) => {
    try {
      if (
        webSession &&
        syncing &&
        !confirm('The keyboard is syncing and will take its per-key settings from this file. Import it?')
      ) {
        return;
      }
      await session.importProfile(new Uint8Array(await file.arrayBuffer()), file.name);
      setMessage(desktop ? `Read ${file.name}. Confirm it above to make it the master copy.` : `Imported ${file.name}.`);
    } catch (e) {
      setMessage(e instanceof Error ? e.message : `Could not read ${file.name}.`);
    }
  };

  // The browser prototype only: the desktop app never offers a factory profile.
  const loadFactory = () => {
    if (!webSession || (state.profile && !confirm('Replace the current profile with factory defaults?'))) return;
    webSession.setProfile(Profile.factory(), 'factory');
    setMessage('Factory defaults loaded.');
  };

  const exportFile = async () => {
    try {
      if (desktopSession) {
        const path = await desktopSession.saveProfile();
        setMessage(path ? `Saved to ${path}.` : 'Export cancelled.');
        return;
      }
      const hmc = await webSession!.exportProfile();
      const url = URL.createObjectURL(new Blob([hmc as BlobPart], { type: 'application/octet-stream' }));
      const a = document.createElement('a');
      a.href = url;
      a.download = 'config.m14.hmc';
      a.click();
      URL.revokeObjectURL(url);
    } catch (e) {
      setMessage(e instanceof Error ? e.message : String(e));
    }
  };

  return (
    <section className="panel">
      <h2>Profile</h2>
      {!(desktop && state.profile) && (
        <p>
          The HM80 never reports its per-key settings, so the computer holds the master copy. If you used the official
        driver, import its file to keep your settings: <code>Documents\config.m14.hmc</code>.
        </p>
      )}
      <p className="fact">{state.profileSource ? SOURCE_TEXT[state.profileSource] : 'No profile yet.'}</p>
      <div className="row">
        <button className={state.profile ? '' : 'primary'} onClick={() => fileInput.current?.click()}>
          Import .hmc file
        </button>
        {webSession && <button onClick={loadFactory}>Use factory defaults</button>}
        <button disabled={!state.profile} onClick={() => void exportFile()}>
          Export backup
        </button>
      </div>
      <input
        ref={fileInput}
        type="file"
        accept=".hmc"
        hidden
        onChange={(e) => {
          const file = e.target.files?.[0];
          e.target.value = '';
          if (file) void importFile(file);
        }}
      />
      {message && <p className="note">{message}</p>}
      {desktop ? (
        <p className="note">
          The master copy is the file <code>profile.hmc</code> in the app's data folder (
          <code>%APPDATA%\io.github.ololonly.open-hm80</code>). The last five versions are kept next to it as backups.
        </p>
      ) : state.profile && (
        <p className="note">
          The copy lives in this browser's storage. Export a backup after changes you care about: if the storage is
          cleared, the settings on the keyboard can no longer be read back.
        </p>
      )}
    </section>
  );
}
