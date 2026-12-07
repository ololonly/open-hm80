import { isTauri } from '@tauri-apps/api/core';
import { useSyncExternalStore } from 'react';
import { DesktopSession } from './desktop';
import { KeyboardSession, type Session, type SessionState } from './session';

/** Running in the desktop app, where the Rust core owns the port and the profile. */
export const desktop = isTauri();

/**
 * One session for the page: there is one keyboard and one port. `session` is what every component may use;
 * `webSession` and `desktopSession` are the same object where it is that kind, for the panels only one has
 * (connecting and Start/Stop syncing in the browser, pairing in the desktop app).
 */
export const [session, webSession, desktopSession]: [Session, KeyboardSession | null, DesktopSession | null] = (() => {
  if (desktop) {
    const core = new DesktopSession();
    return [core, null, core];
  }
  const web = new KeyboardSession();
  return [web, web, null];
})();

export const useSession = (): SessionState => useSyncExternalStore(session.subscribe, session.getState);
