import { useSyncExternalStore } from 'react';
import { KeyboardSession, type SessionState } from './session';

/** One session for the page: there is one keyboard and one port. */
export const session = new KeyboardSession();

export const useSession = (): SessionState => useSyncExternalStore(session.subscribe, session.getState);
