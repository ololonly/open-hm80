import { useSyncExternalStore } from 'react';
import { Session, type SessionState } from './session';

/** One session for the window: there is one keyboard and one core. */
export const session = new Session();

export const useSession = (): SessionState => useSyncExternalStore(session.subscribe, session.getState);
