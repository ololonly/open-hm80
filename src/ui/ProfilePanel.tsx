import { useRef, useState } from 'react';
import type { SessionState } from '../session/session';
import { session } from '../session/useSession';

const SOURCE_TEXT = {
  imported: 'Imported from a .hmc file.',
  stored: "The app's stored profile.",
} as const;

/** Where the master copy of the per-key settings comes from, and a way to keep a backup of it. */
export function ProfilePanel({ state }: { state: SessionState }) {
  const fileInput = useRef<HTMLInputElement>(null);
  const [message, setMessage] = useState<string | null>(null);

  const importFile = async (file: File) => {
    try {
      await session.importProfile(new Uint8Array(await file.arrayBuffer()), file.name);
      setMessage(`Read ${file.name}. Confirm it above to make it the master copy.`);
    } catch (e) {
      setMessage(e instanceof Error ? e.message : `Could not read ${file.name}.`);
    }
  };

  const exportFile = async () => {
    try {
      const path = await session.saveProfile();
      setMessage(path ? `Saved to ${path}.` : 'Export cancelled.');
    } catch (e) {
      setMessage(e instanceof Error ? e.message : String(e));
    }
  };

  return (
    <section className="panel">
      <h2>Profile</h2>
      {!state.profile && (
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
      <p className="note">
        The master copy is the file <code>profile.hmc</code> in the app's data folder (
        <code>%APPDATA%\io.github.ololonly.open-hm80</code>). The last five versions are kept next to it as backups.
      </p>
    </section>
  );
}
