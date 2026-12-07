import { isTauri } from '@tauri-apps/api/core';
import { useSyncExternalStore } from 'react';
import { DesktopSession } from './desktop';
import { KeyboardSession, type SessionState } from './session';

/** Running in the desktop app, which only listens for now. UI that calls {@link session} is not rendered there. */
export const desktop = isTauri();

/** One session for the page: there is one keyboard and one port. */
const store = desktop ? new DesktopSession() : new KeyboardSession();

/**
 * The Web Serial session and its actions. In the desktop app this is a {@link DesktopSession}, which has none
 * of them: calling one there fails loudly instead of doing nothing.
 */
export const session = store as KeyboardSession;

export const useSession = (): SessionState => useSyncExternalStore(store.subscribe, store.getState);
