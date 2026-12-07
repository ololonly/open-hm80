import { useRef, useState } from 'react';
import { Profile, ProfileFormatError } from '../protocol/profile';
import type { SessionState } from '../session/session';
import { session } from '../session/useSession';

const SOURCE_TEXT = {
  imported: 'Imported from a .hmc file.',
  factory: 'Factory defaults.',
} as const;

/** Where the master copy of the per-key settings comes from, and a way to keep a backup of it. */
export function ProfilePanel({ state }: { state: SessionState }) {
  const fileInput = useRef<HTMLInputElement>(null);
  const [message, setMessage] = useState<string | null>(null);
  const syncing = state.phase === 'active';

  const importFile = async (file: File) => {
    try {
      const profile = Profile.fromHmc(new Uint8Array(await file.arrayBuffer()));
      if (syncing && !confirm('The keyboard is syncing and will take its per-key settings from this file. Import it?')) {
        return;
      }
      session.setProfile(profile, 'imported');
      setMessage(`Imported ${file.name}.`);
    } catch (e) {
      setMessage(e instanceof ProfileFormatError ? e.message : `Could not read ${file.name}.`);
    }
  };

  const useFactory = () => {
    if (state.profile && !confirm('Replace the current profile with factory defaults?')) return;
    session.setProfile(Profile.factory(), 'factory');
    setMessage('Factory defaults loaded.');
  };

  const exportFile = () => {
    if (!state.profile) return;
    const url = URL.createObjectURL(new Blob([state.profile.toHmc() as BlobPart], { type: 'application/octet-stream' }));
    const a = document.createElement('a');
    a.href = url;
    a.download = 'config.m14.hmc';
    a.click();
    URL.revokeObjectURL(url);
  };

  return (
    <section className="panel">
      <h2>Profile</h2>
      <p>
        The HM80 never reports its per-key settings, so the computer holds the master copy. If you used the official
        driver, import its file to keep your settings: <code>Documents\config.m14.hmc</code>.
      </p>
      <p className="fact">{state.profileSource ? SOURCE_TEXT[state.profileSource] : 'No profile yet.'}</p>
      <div className="row">
        <button className={state.profile ? '' : 'primary'} onClick={() => fileInput.current?.click()}>
          Import .hmc file
        </button>
        <button onClick={useFactory}>Use factory defaults</button>
        <button disabled={!state.profile} onClick={exportFile}>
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
      {state.profile && (
        <p className="note">
          The copy lives in this browser's storage. Export a backup after changes you care about: if the storage is
          cleared, the settings on the keyboard can no longer be read back.
        </p>
      )}
    </section>
  );
}
