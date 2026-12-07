import { type FirmwareVersion } from '../protocol/constants';
import { Profile } from '../protocol/profile';

const PROFILE_KEY = 'hm80.profile.v1';
const SOURCE_KEY = 'hm80.profileSource.v1';
const ACCEPTED_KEY = 'hm80.acceptedFirmware.v1';

/** Where the master copy of the per-key settings came from. `stored`: the desktop app's profile file. */
export type ProfileSource = 'imported' | 'factory' | 'stored';

const toBase64 = (bytes: Uint8Array): string => btoa(Array.from(bytes, (b) => String.fromCharCode(b)).join(''));
const fromBase64 = (s: string): Uint8Array => Uint8Array.from(atob(s), (c) => c.charCodeAt(0));

/**
 * The profile lives in this origin's localStorage. Browser storage can be cleared, and a lost master copy
 * means the next activation would push whatever replaces it, so the UI keeps offering an export.
 */
export function loadStoredProfile(): { profile: Profile; source: ProfileSource } | null {
  try {
    const stored = localStorage.getItem(PROFILE_KEY);
    if (!stored) return null;
    const source = localStorage.getItem(SOURCE_KEY) === 'factory' ? 'factory' : 'imported';
    return { profile: Profile.fromHmc(fromBase64(stored)), source };
  } catch {
    return null;
  }
}

export function storeProfile(profile: Profile, source: ProfileSource): void {
  try {
    localStorage.setItem(PROFILE_KEY, toBase64(profile.toHmc()));
    localStorage.setItem(SOURCE_KEY, source);
  } catch {
    // Storage is unavailable or full; the profile stays in memory for this session.
  }
}

export function loadAcceptedFirmware(): FirmwareVersion[] {
  try {
    const parsed: unknown = JSON.parse(localStorage.getItem(ACCEPTED_KEY) ?? '[]');
    if (!Array.isArray(parsed)) return [];
    return parsed.filter(
      (v): v is [number, number, number] => Array.isArray(v) && v.length === 3 && v.every((n) => Number.isInteger(n)),
    );
  } catch {
    return [];
  }
}

export function storeAcceptedFirmware(versions: readonly FirmwareVersion[]): void {
  try {
    localStorage.setItem(ACCEPTED_KEY, JSON.stringify(versions));
  } catch {
    // Not persisted; the user is asked again next time.
  }
}
